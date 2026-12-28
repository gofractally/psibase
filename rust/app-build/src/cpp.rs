//! What builds a C++ part: the programs that are run, in order, and
//! every word each is given.
//!
//! [`commands`] says what is run, as data, [`shown`] writes it down, a
//! command a line, and [`run`] runs one of them.
//!
//! A C++ part is built by THREE KINDS OF COMMAND, each one explicit: a
//! compile of each `.cpp` file of its place and one link of the objects,
//! both by the toolchain's `clang++`, and then the optimiser, which is
//! not of the toolchain:
//!
//! ```text
//! <toolchain>/bin/clang++ --target=wasm32-wasip1 --sysroot=<toolchain>/share/wasi-sysroot
//!     <PSIO> <SERVICE> -I<project>/include -I<each header folder of the library>
//!     <STANDARD> <FEATURES> <COMPILE>
//!     -o <built>/objects/<kind>/<source>.o -c <project>/<source>
//!
//! <toolchain>/bin/clang++ --target=wasm32-wasip1 --sysroot=<toolchain>/share/wasi-sysroot
//!     <LINK_SERVICE, with the part's own stack if it says one>
//!     <FEATURES> <LINK> <KEEPS> -Wl,-Map=<built>/objects/<kind>/link.map
//!     <the objects> -o <built>/<kind>.not-optimised.wasm <LINKED>
//!
//! <wasm-opt> <OPTIMISER_FEATURES> <built>/<kind>.not-optimised.wasm
//!     <OPTIMISED> -o <built>/<kind>.wasm
//! ```
//!
//! WHAT THE LINK LEAVES IS NOT WHAT A DEPLOY TAKES, and its name says so
//! ([`NOT_OPTIMISED`]): the tree's own link goes on to optimise the
//! module, by a program the linking compiler looks for on PATH. Here the
//! compiler is given nothing that makes it look for one, and optimising
//! is a command of its own, by a program that is named
//! ([`Kit::optimiser`]). Where none is named there is no third command,
//! and no `<kind>.wasm`. Beside the module the linker writes its map:
//! which member of which library every piece of the module came from.
//!
//! THE FLAGS ARE THE TREE'S OWN, the ones its CMake project compiles and
//! links a service with today. Each is written once, below, as a
//! constant that names the CMake lines it is a copy of, and
//! `tests/cpp.rs` holds each constant to those lines: a change there is
//! seen here. Not copied yet: the options that keep this machine's paths
//! out of what is compiled (`-ffile-prefix-map`, `wasm/CMakeLists.txt`,
//! `file_prefix_maps`). Which name a file gets depends on where the
//! library is, which is not decided.
//!
//! WHAT A PART IS BUILT WITH IS GIVEN, never looked for ([`Kit`]): the
//! toolchain ([`toolchain`]) and psibase's service library
//! ([`Library`]). THE LIBRARY IS COMPILED BY THIS BUILD from the sources
//! a psibase source tree names ([`crate::kit`]): nothing of it is taken
//! ready-made, and nothing that was compiled outside this build is
//! linked but the toolchain's own libraries.
//!
//! A PART THAT USES AN OUTSIDE LIBRARY has more commands before its own
//! ([`Kit::outside`], [`crate::outside`]): a compile of each source of
//! the library, by the same words as any source, with the library's own
//! defines and its own header folder and nothing of psibase's; and one
//! `llvm-ar` that puts those objects into `lib<name>.a` beside the
//! part's objects. The part's own sources are given the library's header
//! folder, and the link is given the library by its path, after the
//! part's objects and before psibase's.
//!
//! ```text
//! <toolchain>/bin/clang --target=wasm32-wasip1 --sysroot=<toolchain>/share/wasi-sysroot
//!     -D<each define of the library> -I<the library's header folder>
//!     <FEATURES> <COMPILE>
//!     -o <built>/objects/<kind>/lib/<name>/<source>.o -c <the library's tree>/<source>
//!
//! <toolchain>/bin/llvm-ar rcs <built>/objects/<kind>/lib<name>.a <the objects>
//! ```
//!
//! Built so far ([`built_so_far`]): a service (the parts a deploy sets
//! as code) that asks for the interfaces of the base services only
//! ([`asks_for_the_base_only`]), with the outside libraries it names. NOT
//! BUILT YET, and refused in words: any other C++ part; a library that
//! is a folder of the project; an outside library whose headers are
//! asked for under another name (`include-as`).

use crate::{kit, outside, App, Language, Origin, Role, Unit};
use std::ffi::OsStr;
use std::fmt;
use std::fs;
use std::path::{Path, PathBuf};
use std::process;

// ---- where the compiler comes from --------------------------------------

/// The variable that names the optimiser, where the command is not given
/// one. It is this build's own: the tree's build takes the first
/// `wasm-opt` of PATH, and a program of PATH is never taken here.
pub const OPTIMISER_VARIABLE: &str = "APP_BUILD_WASM_OPT";

/// The variable that names the toolchain's folder. It is the one the
/// tree's own build reads (`CMakeLists.txt`, `set(WASI_SDK_PREFIX
/// $ENV{WASI_SDK_PREFIX})`; `wasm/toolchain.cmake` takes the compilers
/// from `${WASI_SDK_PREFIX}/bin`).
pub const TOOLCHAIN_VARIABLE: &str = "WASI_SDK_PREFIX";

/// The toolchain's folder, which is NAMED and never looked for: the one
/// the command was given (`given`), else the one [`TOOLCHAIN_VARIABLE`]
/// names (`variable`, as the environment has it). Where neither names
/// one the build stops: no usual place is tried, no other variable is
/// read, and nothing on the machine is searched. A name that is empty
/// names nothing, and is not passed over for the other one.
///
/// Whether the folder holds a toolchain is not looked at here: the first
/// program that is run from it says so.
pub fn toolchain(given: Option<&OsStr>, variable: Option<&OsStr>) -> Result<PathBuf, String> {
    match given.or(variable) {
        Some(folder) if !folder.is_empty() => Ok(PathBuf::from(folder)),
        _ => Err(format!(
            "no toolchain is named: a C++ part is compiled by the clang++ of a WASI SDK, and \
             nothing says where that SDK is. Name its folder (the one that holds bin/clang++) \
             with --toolchain or in {TOOLCHAIN_VARIABLE}. No other place is tried"
        )),
    }
}

// ---- the flags, each written once ------------------------------------------

/// What is compiled for (`wasm/toolchain.cmake`: `set(triple
/// wasm32-wasip1)`, which is the target of both compilers).
pub const TARGET: &str = "wasm32-wasip1";

/// The language (`wasm/CMakeLists.txt`: `set(CMAKE_CXX_STANDARD 23)`,
/// with `set(CMAKE_CXX_EXTENSIONS OFF)`).
pub const STANDARD: &str = "-std=c++23";

/// The instructions a service may hold (`wasm/CMakeLists.txt`:
/// `set(WASM_FEATURES ...)`). Given to every compile and to the link.
pub const FEATURES: &[&str] = &[
    "-msign-ext",
    "-mnontrapping-fptoint",
    "-mbulk-memory",
    "-mwide-arithmetic",
];

/// How every source is compiled (`wasm/CMakeLists.txt`:
/// `target_compile_options(wasm-base INTERFACE ${WASM_FEATURES} ...)`,
/// what follows the features).
pub const COMPILE: &[&str] = &[
    "-fno-exceptions",
    "-DCOMPILING_WASM",
    "-mthread-model",
    "single",
    "-O3",
];

/// What a service's source is told that it is
/// (`libraries/psibase/CMakeLists.txt`:
/// `target_compile_options(psibase-service-base${suffix} PUBLIC ...)`).
pub const SERVICE: &str = "-DCOMPILING_SERVICE";

/// What PSIO's headers are told in a service: no exceptions, its own
/// reader of JSON, and psibase's function for a failed decode
/// (`libraries/CMakeLists.txt`: `target_compile_definitions(psio
/// INTERFACE ...)`).
pub const PSIO: &[&str] = &[
    "-DPSIO_EXCEPTIONS_ENABLED=0",
    "-DPSIO_HAVE_SIMDJSON=0",
    "-DPSIO_CODEC_ABORT_HANDLER=psibase_psio_codec_abort",
];

/// How a service is linked (`libraries/psibase/CMakeLists.txt`:
/// `target_link_options(psibase-service-base${suffix} PUBLIC ...)`, line
/// for line). The one that begins with [`STACK`] is the usual stack: a
/// part that says its own (`stack-size`) is given that in its place.
pub const LINK_SERVICE: &[&str] = &[
    "-Wl,--stack-first",
    "-Wl,--entry,start",
    "-Wl,--export=called",
    "-Wl,--export=psibase_alloc",
    "-Wl,-z,stack-size=8192",
    "-Wl,--no-merge-data-segments",
    "-nostdlib",
];

/// The option that says the size of a service's stack, in bytes.
pub const STACK: &str = "-Wl,-z,stack-size=";

/// How every module is linked (`wasm/CMakeLists.txt`:
/// `target_link_options(wasm-base INTERFACE ${WASM_FEATURES}
/// -B.../sdk/psibase- -Wl,--strip-all -O3 ...)`).
///
/// NOT COPIED, two words of that line: `-B.../sdk/psibase-` and `-O3`.
/// At a link `-O3` does one thing: it makes the compiler look for a
/// program `wasm-opt`, first where `-B` says (the tree's script
/// `psibase-wasm-opt`, which runs the `wasm-opt` of PATH) and then on
/// PATH, and run it on the module the linker made. Here no program is
/// taken from PATH, so the link is given neither word and the module is
/// optimised by a command of its own.
///
/// Not copied either: the tree's `-L` for the libraries it built. Every
/// library is given by its path, and no folder is searched for one.
pub const LINK: &[&str] = &["-Wl,--strip-all"];

/// What the linking compiler tells the linker besides, where it has
/// found a `wasm-opt` to run: the section that says which instructions
/// the module holds stays in, though all else that is not code or data is
/// stripped. The tree's modules have that section, so it is asked for
/// here in so many words.
pub const KEEPS: &str = "-Wl,--keep-section=target_features";

/// The option that has the linker write its map, before the file's name.
pub const MAP: &str = "-Wl,-Map=";

/// The name of the map, in the folder of the part's objects.
pub const MAP_FILE: &str = "link.map";

/// How the module the linker leaves ends, in the place of `.wasm`: it is
/// not optimised, and it is not what a deploy takes.
pub const NOT_OPTIMISED: &str = ".not-optimised.wasm";

/// The instructions the optimiser is told a module may hold
/// (`libraries/psibase/sdk/psibase-wasm-opt`: `features="..."`, word for
/// word: it is what the tree's own build gives its `wasm-opt`).
pub const OPTIMISER_FEATURES: &[&str] = &[
    "--enable-sign-ext",
    "--enable-nontrapping-float-to-int",
    "--enable-simd",
    "--enable-bulk-memory",
    "--enable-wide-arithmetic",
    "--enable-multivalue",
];

/// How far a module is optimised: the `-O3` of the tree's link line
/// ([`LINK`] says why it is not the link's here), which the linking
/// compiler passes on to the `wasm-opt` it runs.
pub const OPTIMISED: &str = "-O3";

/// The oldest Binaryen whose `wasm-opt` reads the instructions a service
/// is compiled with (`wasm/CMakeLists.txt`: "binaryen 133 or newer").
pub const OPTIMISER_AT_LEAST: u32 = 133;

/// One thing a service is linked with.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Linked {
    /// Compiled code of psibase's library: the file `lib<name>.a` of
    /// [`Library::compiled`], given by its path.
    Library(&'static str),
    /// A library of the toolchain's own, asked for by name (`-l<name>`):
    /// the compiler finds it in its own folders.
    Toolchain(&'static str),
}

/// What a service is linked with after its own objects, in this order
/// (`libraries/psibase/CMakeLists.txt`:
/// `target_link_libraries(psibase-service-simple-malloc${suffix}
/// INTERFACE ...)`, which is what `add_system_service` links auth-any
/// with; `psibase-service-base` brings `psibase`). Each
/// [`Linked::Library`] is a library of the kit (`crate::kit`).
///
/// NOT AS THE TREE HAS IT: there `psibase` brings OpenSSL's `crypto` and
/// `z` besides, which are compiled outside the build. Here nothing
/// compiled outside is linked, so neither is on the line, and the
/// sources of `psibase` that call into them are not in the kit's
/// library. A service that needs one of them is not linked: the linker
/// names what it did not find.
///
/// The order is part of it: `psibase-service-verbose-abort` stands
/// before `c++`, which has a weak function of the same name, and of two
/// libraries the linker takes the first. `c++abi-replacements` and
/// `c-simple-malloc` are the toolchain's C++ runtime and C library with
/// one member of each replaced by the tree's.
///
/// The last one is the toolchain's `libclang_rt.builtins.a`. The tree
/// looks for that file in the toolchain's folder, under two names; here
/// the compiler is asked for it by name and nothing is looked for.
pub const LINKED: &[Linked] = &[
    Linked::Library("psibase-service-base"),
    Linked::Library("psibase"),
    Linked::Library("psibase-service-verbose-abort"),
    Linked::Toolchain("c++"),
    Linked::Library("c++abi-replacements"),
    Linked::Library("c-simple-malloc"),
    Linked::Library("psibase-service-wasi-polyfill"),
    Linked::Toolchain("clang_rt.builtins"),
];

// ---- what a part is built with ---------------------------------------------

/// What a C++ part is built with besides its own project. Each is GIVEN:
/// nothing here is looked for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Kit {
    /// The toolchain's folder ([`toolchain`]). Its `bin/clang++` compiles
    /// and links; its `share/wasi-sysroot` is the C and C++ library
    /// (`CMakeLists.txt`: `-DCMAKE_SYSROOT=${WASI_SDK_PREFIX}/share/wasi-sysroot`).
    pub toolchain: PathBuf,
    pub library: Library,
    /// Binaryen's `wasm-opt`, the program itself by its path
    /// ([`optimiser_is`]). It is not of the toolchain, and it is never
    /// taken from PATH. `None` is the choice to stop after the link:
    /// then no part gets its `<kind>.wasm`, and what the link left is
    /// named as not optimised.
    pub optimiser: Option<PathBuf>,
    /// The outside libraries the app's C++ parts use, each as it was
    /// taken from its archive ([`outside::take`]).
    pub outside: Vec<outside::Taken>,
}

/// psibase's service library, as every C++ part is given it unasked.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Library {
    /// Its header folders, in the order the compiler is given them,
    /// after the project's own: psibase's headers, those they need
    /// (PSIO's, Boost's), and those of the services a service calls
    /// ([`kit::Description::header_folders`]).
    pub headers: Vec<PathBuf>,
    /// The folder of its compiled code: a file `lib<name>.a` for every
    /// [`Linked::Library`] of [`LINKED`]. WHO MADE IT IS NOT ASSUMED
    /// HERE: the link takes the folder as it is given. Today this build
    /// compiles it into its cache ([`crate::library`]); a folder made
    /// otherwise and held to what it is said to be is given the same
    /// way.
    pub compiled: PathBuf,
    /// One line that says what made that folder's libraries, for the one
    /// who reads what was built ([`crate::library::Plan::made_by`]).
    pub made_by: String,
}

// ---- the commands ------------------------------------------------------------

/// What a command does.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Does {
    /// Compiles one source, named by its path in the project.
    Compile { source: String },
    /// Compiles one source of an outside library the part uses, named
    /// by its path in the library's tree.
    CompileOutside { library: String, source: String },
    /// Puts an outside library's objects into its `lib<name>.a`.
    Archive { library: String },
    /// Links the part's objects into its module.
    Link,
    /// Optimises the module the link left.
    Optimise,
}

/// One program that is run, and every word it is given.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Command {
    pub role: Role,
    pub does: Does,
    pub program: PathBuf,
    pub args: Vec<String>,
    /// The file it writes: an object, a library, the part's module as
    /// the linker leaves it, or the module.
    pub makes: PathBuf,
}

impl Command {
    /// The part and what is done: `[service] src/AuthAny.cpp`; for a
    /// library the part uses, `[service] secp256k1: src/secp256k1.c`.
    pub fn label(&self) -> String {
        let does = match &self.does {
            Does::Compile { source } => source.clone(),
            Does::CompileOutside { library, source } => format!("{library}: {source}"),
            Does::Archive { library } => format!("{library}: archive"),
            Does::Link => "link".to_string(),
            Does::Optimise => "optimise".to_string(),
        };
        format!("[{}] {does}", self.role.table())
    }
}

impl fmt::Display for Command {
    /// One line: the part, what is done, and the command as a shell
    /// takes it.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "{}: {}",
            self.label(),
            word(&self.program.display().to_string())
        )?;
        for arg in &self.args {
            write!(f, " {}", word(arg))?;
        }
        Ok(())
    }
}

/// The commands as text, a command a line.
pub fn shown(commands: &[Command]) -> String {
    commands
        .iter()
        .map(|command| format!("{command}\n"))
        .collect()
}

/// A word as a shell takes it: as it is, or in single quotes where it
/// holds anything a shell would split it at or read.
pub(crate) fn word(text: &str) -> String {
    let plain = !text.is_empty()
        && text
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"-_=+,./:@%".contains(&b));
    if plain {
        text.to_string()
    } else {
        format!("'{}'", text.replace('\'', "'\\''"))
    }
}

/// The compiler of a source and every word it is given before the `-o`:
/// `clang++`, or for a `.c` file `clang` and no [`STANDARD`]
/// (`wasm/toolchain.cmake`: `CMAKE_C_COMPILER`, `CMAKE_CXX_COMPILER`).
/// `defines` are words as the compiler takes them (`-DNAME`), `folders`
/// the header folders. A service's source and a source of psibase's
/// library are compiled by these words alike.
pub(crate) fn compiles(
    toolchain: &Path,
    source: &str,
    defines: &[String],
    folders: &[PathBuf],
) -> (PathBuf, Vec<String>) {
    let c = source.ends_with(".c");
    let mut args = vec![
        format!("--target={TARGET}"),
        format!(
            "--sysroot={}",
            toolchain.join("share/wasi-sysroot").display()
        ),
    ];
    args.extend(defines.iter().cloned());
    args.extend(
        folders
            .iter()
            .map(|folder| format!("-I{}", folder.display())),
    );
    if !c {
        args.push(STANDARD.to_string());
    }
    args.extend(FEATURES.iter().chain(COMPILE).map(|flag| flag.to_string()));
    let compiler = if c { "bin/clang" } else { "bin/clang++" };
    (toolchain.join(compiler), args)
}

/// The folder of the toolchain's own libraries (`libc.a`, `libc++abi.a`).
pub(crate) fn toolchain_libraries(toolchain: &Path) -> PathBuf {
    toolchain.join("share/wasi-sysroot/lib").join(TARGET)
}

/// What builds the app's C++ parts, in the order of the parts: for each,
/// the compiles and the `lib<name>.a` of every outside library it uses,
/// a compile of every source, then the link, then (where an optimiser is
/// named) the optimiser. The objects go to `<built>/objects/<kind>/`,
/// each named by its source's path in the project (a library's below
/// `lib/<name>/`, by its path in the library's tree), the linker's map
/// goes beside them, what the link leaves to
/// `<built>/<kind>.not-optimised.wasm` ([`NOT_OPTIMISED`]) and the module
/// to `<built>/<kind>.wasm` ([`Role::built`]). A part in another language
/// has no command here.
///
/// Every path is used as it is given. Nothing is run, and nothing is
/// read: the project's folder is not looked at again, the app is as
/// [`crate::read`] found it, and an outside library as it was taken.
pub fn commands(
    project: &Path,
    app: &App,
    built: &Path,
    kit: &Kit,
) -> Result<Vec<Command>, String> {
    built_so_far(app)?;
    let mut all = Vec::new();
    for unit in &app.units {
        if let Language::Cpp { sources } = &unit.language {
            part(project, unit, sources, built, kit, &mut all)?;
        }
    }
    Ok(all)
}

/// WHAT THIS BUILD DOES NOT BUILD YET IS REFUSED, in words, by the
/// description alone: nothing is read and nothing is run for it, so a
/// whole build asks this before it takes any library from its archive.
/// Refused: a C++ part that is no service whose module is set as code;
/// a part that names a library which is a folder of the project; a part
/// that names an outside library whose headers are asked for under
/// another name (`include-as`); a part with no source, or with a source
/// outside its place.
pub fn built_so_far(app: &App) -> Result<(), String> {
    for unit in &app.units {
        let Language::Cpp { sources } = &unit.language else {
            continue;
        };
        let table = unit.role.table();
        if unit.role.code_of().is_none() {
            return Err(format!(
                "[{table}] is written in C++: of C++ parts only a service whose module is set \
                 as code is built so far ([service], [query], [index.N], [validate])"
            ));
        }
        for name in &unit.uses {
            let origin = app
                .libraries
                .iter()
                .find(|library| &library.name == name)
                .map(|library| &library.origin);
            match origin {
                Some(Origin::Outside {
                    include_as: None, ..
                }) => {}
                Some(Origin::Outside {
                    include_as: Some(under),
                    ..
                }) => {
                    return Err(format!(
                        "[{table}] uses {name}, whose headers are asked for as <{under}/...> \
                         (include-as): an outside library is built so far only where its \
                         headers are asked for as they lie in its header folder, and the part \
                         is not built without it"
                    ))
                }
                Some(Origin::Project { folder }) => {
                    return Err(format!(
                        "[{table}] uses {name}, a library of the project ({folder}/): of the \
                         libraries a C++ part names only an outside one is built so far, and \
                         the part is not built without it"
                    ))
                }
                None => {
                    return Err(format!(
                        "[{table}] uses {name}, and the app has no library of that name"
                    ))
                }
            }
        }
        if sources.is_empty() {
            return Err(format!(
                "[{table}] has no source: a C++ part is built from the .cpp files of its place, \
                 and none of `{}` is listed",
                unit.source
            ));
        }
        if let Some(source) = sources.iter().find(|source| !within(source, &unit.source)) {
            return Err(format!(
                "[{table}] lists `{source}`, which is not a file of its place `{}`: a part is \
                 built from the files of its own place and from no other",
                unit.source
            ));
        }
    }
    Ok(())
}

fn part(
    project: &Path,
    unit: &Unit,
    sources: &[String],
    built: &Path,
    kit: &Kit,
    all: &mut Vec<Command>,
) -> Result<(), String> {
    // (what is not built yet was refused by `built_so_far`)
    let mut used: Vec<&outside::Taken> = Vec::new();
    for name in &unit.uses {
        let Some(taken) = kit.outside.iter().find(|taken| &taken.name == name) else {
            return Err(format!(
                "[{}] uses {name}, and no library of that name was taken from its archive: a \
                 part's commands are planned with every outside library it uses",
                unit.role.table()
            ));
        };
        used.push(taken);
    }

    let module = unit.role.built();
    let kind = module.trim_end_matches(".wasm");
    let objects = built.join("objects").join(kind);
    let defines: Vec<String> = PSIO
        .iter()
        .chain([&SERVICE])
        .map(|define| define.to_string())
        .collect();
    let folders: Vec<PathBuf> = unit
        .own_headers
        .iter()
        .map(|folder| project.join(folder))
        .chain(used.iter().map(|taken| taken.include.clone()))
        .chain(kit.library.headers.iter().cloned())
        .collect();

    // Each outside library first: its sources, told what the library is
    // told and given its own headers, and its `lib<name>.a`.
    let mut libraries = Vec::new();
    for taken in &used {
        let told: Vec<String> = taken
            .defines
            .iter()
            .map(|define| format!("-D{define}"))
            .collect();
        let given = [taken.include.clone()];
        let mut members = Vec::new();
        for source in &taken.sources {
            let object = objects
                .join("lib")
                .join(&taken.name)
                .join(format!("{source}.o"));
            let (program, mut args) = compiles(&kit.toolchain, source, &told, &given);
            args.extend([
                "-o".to_string(),
                object.display().to_string(),
                "-c".to_string(),
                taken.folder.join(source).display().to_string(),
            ]);
            all.push(Command {
                role: unit.role,
                does: Does::CompileOutside {
                    library: taken.name.clone(),
                    source: source.clone(),
                },
                program,
                args,
                makes: object.clone(),
            });
            members.push(object);
        }
        let library = objects.join(format!("lib{}.a", taken.name));
        let mut args = vec!["rcs".to_string(), library.display().to_string()];
        args.extend(members.iter().map(|object| object.display().to_string()));
        all.push(Command {
            role: unit.role,
            does: Does::Archive {
                library: taken.name.clone(),
            },
            program: kit.toolchain.join("bin/llvm-ar"),
            args,
            makes: library.clone(),
        });
        libraries.push(library);
    }

    let mut made = Vec::new();
    for source in sources {
        let object = objects.join(format!("{source}.o"));
        let (program, mut args) = compiles(&kit.toolchain, source, &defines, &folders);
        args.extend([
            "-o".to_string(),
            object.display().to_string(),
            "-c".to_string(),
            project.join(source).display().to_string(),
        ]);
        all.push(Command {
            role: unit.role,
            does: Does::Compile {
                source: source.clone(),
            },
            program,
            args,
            makes: object.clone(),
        });
        made.push(object);
    }

    let module = built.join(format!("{kind}{NOT_OPTIMISED}"));
    let mut args = vec![
        format!("--target={TARGET}"),
        format!(
            "--sysroot={}",
            kit.toolchain.join("share/wasi-sysroot").display()
        ),
    ];
    args.extend(LINK_SERVICE.iter().map(|option| match unit.stack_size {
        Some(bytes) if option.starts_with(STACK) => format!("{STACK}{bytes}"),
        _ => option.to_string(),
    }));
    args.extend(FEATURES.iter().map(|flag| flag.to_string()));
    args.extend(LINK.iter().map(|flag| flag.to_string()));
    args.push(KEEPS.to_string());
    args.push(format!("{MAP}{}", objects.join(MAP_FILE).display()));
    args.extend(made.iter().map(|object| object.display().to_string()));
    args.extend(["-o".to_string(), module.display().to_string()]);
    // (before psibase's and the toolchain's: a library asks the C library)
    args.extend(
        libraries
            .iter()
            .map(|library| library.display().to_string()),
    );
    args.extend(LINKED.iter().map(|linked| {
        match linked {
            Linked::Library(name) => kit
                .library
                .compiled
                .join(format!("lib{name}.a"))
                .display()
                .to_string(),
            Linked::Toolchain(name) => format!("-l{name}"),
        }
    }));
    all.push(Command {
        role: unit.role,
        does: Does::Link,
        // (the compiler links: it knows the toolchain's own libraries)
        program: kit.toolchain.join("bin/clang++"),
        args,
        makes: module.clone(),
    });

    if let Some(optimiser) = &kit.optimiser {
        let optimised = built.join(unit.role.built());
        let mut args: Vec<String> = OPTIMISER_FEATURES
            .iter()
            .map(|feature| feature.to_string())
            .collect();
        args.extend([
            module.display().to_string(),
            OPTIMISED.to_string(),
            "-o".to_string(),
            optimised.display().to_string(),
        ]);
        all.push(Command {
            role: unit.role,
            does: Does::Optimise,
            program: optimiser.clone(),
            args,
            makes: optimised,
        });
    }
    Ok(())
}

/// What the optimiser says it is, where it is one this build can use:
/// the program is asked for its version, as the tree's own build asks the
/// `wasm-opt` of PATH (`wasm/CMakeLists.txt`), and one older than
/// [`OPTIMISER_AT_LEAST`] is refused, since it cannot read a service.
pub fn optimiser_is(program: &Path) -> Result<String, String> {
    let not_one = |why: String| {
        format!(
            "{} is not an optimiser this build can use: {why}. Name Binaryen's wasm-opt \
             ({OPTIMISER_AT_LEAST} or newer), the program itself, with --wasm-opt or in \
             {OPTIMISER_VARIABLE}",
            program.display()
        )
    };
    let said = process::Command::new(program)
        .arg("--version")
        .stdin(process::Stdio::null())
        .output()
        .map_err(|why| not_one(format!("it could not be run ({why})")))?;
    let text = String::from_utf8_lossy(&said.stdout).trim().to_string();
    // (the tree's own reading of it: the number after the word `version`)
    let version = text
        .split("version ")
        .nth(1)
        .map(|rest| {
            rest.chars()
                .take_while(char::is_ascii_digit)
                .collect::<String>()
        })
        .and_then(|digits| digits.parse::<u32>().ok());
    match version {
        Some(version) if version >= OPTIMISER_AT_LEAST => Ok(text),
        _ => Err(not_one(format!(
            "asked for its version it says '{text}', and Binaryen {OPTIMISER_AT_LEAST} or \
             newer is required: older versions cannot read the wide-arithmetic instructions \
             services are compiled with"
        ))),
    }
}

/// Whether `source` is a file of `place`: the place itself where that is
/// one file, else a path below it. A path that steps up or begins at the
/// root is of no place.
fn within(source: &str, place: &str) -> bool {
    let plain = source
        .split('/')
        .all(|name| !name.is_empty() && name != "." && name != "..");
    plain
        && (source == place
            || source
                .strip_prefix(place)
                .is_some_and(|rest| rest.starts_with('/')))
}

// ---- running a command ---------------------------------------------------------

/// Runs one command, as it is written: the program, with its words as
/// they are, in no shell. The folder of the file it makes is made first,
/// and a file of that name that is there already is removed, so that
/// what is there afterwards is what this run left.
///
/// What the program said is given back where it ended well (a compiler's
/// warnings; mostly nothing). Where it did not, or left no file, that is
/// the fault, with the command and what it said.
pub fn run(command: &Command) -> Result<String, String> {
    let label = command.label();
    let made = &command.makes;
    if let Some(folder) = made.parent() {
        fs::create_dir_all(folder)
            .map_err(|why| format!("{label}: {}: {why}", folder.display()))?;
    }
    if made.exists() {
        fs::remove_file(made).map_err(|why| format!("{label}: {}: {why}", made.display()))?;
    }
    let ended = process::Command::new(&command.program)
        .args(&command.args)
        .stdin(process::Stdio::null())
        .output()
        .map_err(|why| {
            format!(
                "{label}: {} could not be run ({why}). Nothing was made",
                command.program.display()
            )
        })?;
    let mut said = String::from_utf8_lossy(&ended.stdout).into_owned();
    said.push_str(&String::from_utf8_lossy(&ended.stderr));
    if !ended.status.success() {
        return Err(format!(
            "{label} failed: the command ended with {}. The command, and what it said:\n\
             {command}\n{}",
            ended.status,
            said.trim_end()
        ));
    }
    if !made.is_file() {
        return Err(format!(
            "{label} failed: the command ended well and left no {}. The command:\n{command}",
            made.display()
        ));
    }
    Ok(said)
}

// ---- what a part asks for ------------------------------------------------------

/// How a service's interface is asked for: `#include
/// <services/system/Transact.hpp>`.
pub const SERVICES: &str = "services/";

/// A C++ part is given the interfaces of THE BASE SERVICES, which the
/// kit of the psibase tree names (`services`), and the project's own
/// headers. A part that asks for the interface of another service is
/// refused here, in words, before any compiler is run: what such an
/// interface is built from is not said until a project has a lock
/// (gofractally/psibase#3422, step 7).
///
/// Read for it: every source of the part, each file of the project they
/// ask for, and each interface of the base they ask for, since an
/// interface can ask for another. A line is taken as it is written: one
/// that a condition switches off counts.
pub fn asks_for_the_base_only(
    project: &Path,
    app: &App,
    kit: &kit::Description,
    psibase: &Path,
) -> Result<(), String> {
    for unit in &app.units {
        let Language::Cpp { sources } = &unit.language else {
            continue;
        };
        let own = unit.own_headers.as_ref().map(|folder| project.join(folder));
        // The files to read, in the order they were asked for: where the
        // file is, and how a person names it.
        let mut files: Vec<(PathBuf, String)> = sources
            .iter()
            .map(|source| (project.join(source), source.clone()))
            .collect();
        let mut next = 0;
        while next < files.len() {
            let (file, name) = files[next].clone();
            next += 1;
            // (a file that cannot be read is the compiler's to refuse)
            let Ok(bytes) = fs::read(&file) else {
                continue;
            };
            let text = String::from_utf8_lossy(&bytes);
            for (number, line) in text.lines().enumerate() {
                let Some((asked, quoted)) = included(line) else {
                    continue;
                };
                // the project's own: beside the file that asks, or in
                // the project's headers
                let beside = file.parent().filter(|_| quoted).map(|at| at.join(asked));
                let in_own = own.as_ref().map(|folder| folder.join(asked));
                let found = match beside.into_iter().chain(in_own).find(|at| at.is_file()) {
                    Some(at) => {
                        let name = match at.strip_prefix(project) {
                            Ok(within) => within.display().to_string(),
                            Err(_) => at.display().to_string(),
                        };
                        Some((at, name))
                    }
                    None if !asked.starts_with(SERVICES) => continue,
                    // the base's
                    None => kit
                        .services
                        .iter()
                        .find(|folder| psibase.join(folder).join(asked).is_file())
                        .map(|folder| {
                            (
                                psibase.join(folder).join(asked),
                                format!("psibase's {folder}/{asked}"),
                            )
                        }),
                };
                match found {
                    Some(found) => {
                        if !files.iter().any(|(at, _)| *at == found.0) {
                            files.push(found);
                        }
                    }
                    None => {
                        return Err(format!(
                            "[{}] asks for <{asked}> ({name} line {}), the interface of a \
                             service that is not of the base: no folder of the kit's `services` \
                             holds it ({}), and the project's own headers do not. The interface \
                             of another service is given when the project has a lock \
                             (gofractally/psibase#3422, step 7)",
                            unit.role.table(),
                            number + 1,
                            kit::DESCRIPTION
                        ))
                    }
                }
            }
        }
    }
    Ok(())
}

/// What a line asks for, where it is an `#include`: the path, and
/// whether it is in quotes.
fn included(line: &str) -> Option<(&str, bool)> {
    let rest = line.trim_start().strip_prefix('#')?.trim_start();
    let rest = rest.strip_prefix("include")?.trim_start();
    if let Some(rest) = rest.strip_prefix('<') {
        Some((&rest[..rest.find('>')?], false))
    } else {
        let rest = rest.strip_prefix('"')?;
        Some((&rest[..rest.find('"')?], true))
    }
}
