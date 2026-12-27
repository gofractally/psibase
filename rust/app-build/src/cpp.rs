//! What builds a C++ part: the programs that are run, in order, and
//! every word each is given.
//!
//! NOTHING IS RUN HERE YET. [`commands`] says what would be run, as data,
//! and [`shown`] writes it down, a command a line.
//!
//! A C++ part is built by one compile of each `.cpp` file of its place
//! and one link of the objects, both by the toolchain's `clang++`:
//!
//! ```text
//! <toolchain>/bin/clang++ --target=wasm32-wasip1 --sysroot=<toolchain>/share/wasi-sysroot
//!     <PSIO> <SERVICE> -I<project>/include -I<each header folder of the library>
//!     <STANDARD> <FEATURES> <COMPILE>
//!     -o <built>/objects/<kind>/<source>.o -c <project>/<source>
//!
//! <toolchain>/bin/clang++ --target=wasm32-wasip1 --sysroot=<toolchain>/share/wasi-sysroot
//!     <LINK_SERVICE, with the part's own stack if it says one>
//!     <FEATURES> -B<scripts>/psibase- <LINK>
//!     <the objects> -o <built>/<kind>.wasm <LINKED>
//! ```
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
//! Built so far: a service (the parts a deploy sets as code) that names
//! no library. Any other C++ part is refused in words.

use crate::{App, Language, Role, Unit};
use std::ffi::OsStr;
use std::fmt;
use std::path::{Path, PathBuf};

// ---- where the compiler comes from --------------------------------------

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
             in {TOOLCHAIN_VARIABLE}. No other place is tried"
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
/// -B.../sdk/psibase- ...)`, what follows the `-B`). The tree's `-L` for
/// the libraries it built is not copied: here every library is given by
/// its path, and no folder is searched for one.
pub const LINK: &[&str] = &["-Wl,--strip-all", "-O3"];

/// What `-B` is given, after the folder of the tree's script
/// `psibase-wasm-opt` ([`Library::scripts`]). With it, and `-O3`, the
/// linking compiler runs that script on the module the linker made: the
/// script runs `wasm-opt` with the instructions a service may hold.
pub const OPTIMISER: &str = "psibase-";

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
}

/// psibase's service library, as every C++ part is given it unasked.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Library {
    /// Its header folders, in the order the compiler is given them,
    /// after the project's own: psibase's headers, those they need
    /// (PSIO's, Boost's), and those of the services a service calls.
    pub headers: Vec<PathBuf>,
    /// The folder of its compiled code: a file `lib<name>.a` for every
    /// [`Linked::Library`] of [`LINKED`].
    pub compiled: PathBuf,
    /// The folder of the script `psibase-wasm-opt` ([`OPTIMISER`]).
    pub scripts: PathBuf,
}

// ---- the commands ------------------------------------------------------------

/// What a command does.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Does {
    /// Compiles one source, named by its path in the project.
    Compile { source: String },
    /// Links the part's objects into its module.
    Link,
}

/// One program that is run, and every word it is given.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Command {
    pub role: Role,
    pub does: Does,
    pub program: PathBuf,
    pub args: Vec<String>,
    /// The file it writes: an object, or the part's module.
    pub makes: PathBuf,
}

impl fmt::Display for Command {
    /// One line: the part, what is done, and the command as a shell
    /// takes it.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let does = match &self.does {
            Does::Compile { source } => source.as_str(),
            Does::Link => "link",
        };
        write!(
            f,
            "[{}] {does}: {}",
            self.role.table(),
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
fn word(text: &str) -> String {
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

/// What builds the app's C++ parts, in the order of the parts: for each,
/// a compile of every source and then the link. The objects go to
/// `<built>/objects/<kind>/`, each named by its source's path in the
/// project, and the module to `<built>/<kind>.wasm` ([`Role::built`]).
/// A part in another language has no command here.
///
/// Every path is used as it is given. Nothing is run, and nothing is
/// read: the project's folder is not looked at again, the app is as
/// [`crate::read`] found it.
pub fn commands(
    project: &Path,
    app: &App,
    built: &Path,
    kit: &Kit,
) -> Result<Vec<Command>, String> {
    let mut all = Vec::new();
    for unit in &app.units {
        if let Language::Cpp { sources } = &unit.language {
            part(project, unit, sources, built, kit, &mut all)?;
        }
    }
    Ok(all)
}

fn part(
    project: &Path,
    unit: &Unit,
    sources: &[String],
    built: &Path,
    kit: &Kit,
    all: &mut Vec<Command>,
) -> Result<(), String> {
    let table = unit.role.table();
    if unit.role.code_of().is_none() {
        return Err(format!(
            "[{table}] is written in C++: of C++ parts only a service whose module is set as \
             code is built so far ([service], [query], [index.N], [validate])"
        ));
    }
    if !unit.uses.is_empty() {
        return Err(format!(
            "[{table}] uses {}: the libraries a C++ part names are not built yet, and the part \
             is not built without them",
            unit.uses.join(", ")
        ));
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
            "[{table}] lists `{source}`, which is not a file of its place `{}`: a part is built \
             from the files of its own place and from no other",
            unit.source
        ));
    }

    let compiler = kit.toolchain.join("bin/clang++");
    let begins = [
        format!("--target={TARGET}"),
        format!(
            "--sysroot={}",
            kit.toolchain.join("share/wasi-sysroot").display()
        ),
    ];
    let module = unit.role.built();
    let objects = built.join("objects").join(module.trim_end_matches(".wasm"));

    let mut made = Vec::new();
    for source in sources {
        let object = objects.join(format!("{source}.o"));
        let mut args = begins.to_vec();
        args.extend(PSIO.iter().map(|define| define.to_string()));
        args.push(SERVICE.to_string());
        let own = unit.own_headers.iter().map(|folder| project.join(folder));
        for folder in own.chain(kit.library.headers.iter().cloned()) {
            args.push(format!("-I{}", folder.display()));
        }
        args.push(STANDARD.to_string());
        args.extend(FEATURES.iter().chain(COMPILE).map(|flag| flag.to_string()));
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
            program: compiler.clone(),
            args,
            makes: object.clone(),
        });
        made.push(object);
    }

    let module = built.join(module);
    let mut args = begins.to_vec();
    args.extend(LINK_SERVICE.iter().map(|option| match unit.stack_size {
        Some(bytes) if option.starts_with(STACK) => format!("{STACK}{bytes}"),
        _ => option.to_string(),
    }));
    args.extend(FEATURES.iter().map(|flag| flag.to_string()));
    args.push(format!(
        "-B{}",
        kit.library.scripts.join(OPTIMISER).display()
    ));
    args.extend(LINK.iter().map(|flag| flag.to_string()));
    args.extend(made.iter().map(|object| object.display().to_string()));
    args.extend(["-o".to_string(), module.display().to_string()]);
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
        program: compiler,
        args,
        makes: module,
    });
    Ok(())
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
