//! What builds a C++ part: where its compiler comes from, the commands
//! that are run, every word of them, how one is run, what a part may ask
//! for, and which optimiser is one.
//!
//! No compiler is run by these tests, and none is looked for: the
//! commands are read, and where one is run its program is a small script
//! the test writes (tests/real.rs runs the real one). The real projects
//! are read where they lie in the tree; the others are written into a
//! folder of their own under the build's scratch folder and removed when
//! their test ends.

mod script;

use app_build::cpp::{
    self, asks_for_the_base_only, commands, optimiser_is, run, shown, toolchain, Command, Does,
    Kit, Library, Linked, TOOLCHAIN_VARIABLE,
};
use app_build::outside::Taken;
use app_build::{kit, read, App, Language, Role};
use std::ffi::OsStr;
use std::fs;
use std::path::{Path, PathBuf};

fn tree() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn text_of(file: &str) -> String {
    fs::read_to_string(tree().join(file)).unwrap_or_else(|e| panic!("{file}: {e}"))
}

fn name(text: &str) -> Option<&OsStr> {
    Some(OsStr::new(text))
}

// ---- where the compiler comes from ------------------------------------------

/// The compiler comes from one named place: the folder the command was
/// given, else the folder the variable names. The variable is the one
/// the tree's own build reads.
#[test]
fn the_toolchain_is_the_one_that_is_named() {
    assert_eq!(TOOLCHAIN_VARIABLE, "WASI_SDK_PREFIX");
    assert!(text_of("wasm/toolchain.cmake")
        .contains("set(CMAKE_CXX_COMPILER ${WASI_SDK_PREFIX}/bin/clang++)"));
    assert!(text_of("CMakeLists.txt").contains("set(WASI_SDK_PREFIX $ENV{WASI_SDK_PREFIX})"));

    assert_eq!(
        toolchain(None, name("/opt/wasi-sdk")).unwrap(),
        Path::new("/opt/wasi-sdk")
    );
    assert_eq!(
        toolchain(name("/given"), None).unwrap(),
        Path::new("/given")
    );
    // Both: the one the command was given.
    assert_eq!(
        toolchain(name("/given"), name("/opt/wasi-sdk")).unwrap(),
        Path::new("/given")
    );
}

/// Named nowhere: the build stops and says so. Nothing is looked for in
/// its place. A name that is empty names nothing, and is not passed over
/// for the other one.
#[test]
fn a_toolchain_that_is_not_named() {
    const SAID: &str = "no toolchain is named: a C++ part is compiled by the clang++ of a WASI \
                        SDK, and nothing says where that SDK is. Name its folder (the one that \
                        holds bin/clang++) with --toolchain or in WASI_SDK_PREFIX. No other \
                        place is tried";
    assert_eq!(toolchain(None, None).unwrap_err(), SAID);
    assert_eq!(toolchain(None, name("")).unwrap_err(), SAID);
    assert_eq!(
        toolchain(name(""), name("/opt/wasi-sdk")).unwrap_err(),
        SAID
    );
}

// ---- the commands of a part ---------------------------------------------------

/// A project made for one test, under the build's scratch folder.
struct Project(PathBuf);

impl Project {
    /// `files`: path in the project, and text. `app.toml` is one of them.
    fn new(name: &str, files: &[(&str, &str)]) -> Project {
        let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("app-cpp-{name}"));
        if dir.exists() {
            fs::remove_dir_all(&dir).unwrap();
        }
        for (path, text) in files {
            let path = dir.join(path);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, text).unwrap();
        }
        Project(dir)
    }

    fn read(&self) -> App {
        read(&self.0).unwrap_or_else(|fault| panic!("{fault}"))
    }
}

impl Drop for Project {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

/// Every file of `from`, at any depth, copied to `to`.
fn copy_folder(from: &Path, to: &Path) {
    fs::create_dir_all(to).unwrap();
    for entry in fs::read_dir(from).unwrap_or_else(|e| panic!("{}: {e}", from.display())) {
        let entry = entry.unwrap();
        let to = to.join(entry.file_name());
        if entry.path().is_dir() {
            copy_folder(&entry.path(), &to);
        } else {
            fs::copy(entry.path(), to).unwrap();
        }
    }
}

/// auth-any's service in C++, described as the project of its own that
/// it is to be. Its folder in the tree (packages/system/AuthAny) holds
/// the service twice, in Rust and in C++, and the description there is of
/// the Rust one; a project holds one implementation of each part. So the
/// project is made here: this description, and the folder's real src/ and
/// include/ as they are in the tree.
const AUTH_ANY_IN_CPP: &str = "\
# auth-any's service in C++. The same account as the Rust one; the
# project's own name keeps the two projects' code files apart.
account = \"auth-any\"
name = \"auth-any-cpp\"

# Every .cpp file in src/. The project's include/ is given unasked.
[service]
source = \"src\"
";

fn auth_any_in_cpp() -> Project {
    in_cpp("auth-any", AUTH_ANY_IN_CPP, "packages/system/AuthAny")
}

/// A project of a service's C++ sources: `description`, and the real
/// src/ and include/ of the service's folder in the tree.
fn in_cpp(name: &str, description: &str, real: &str) -> Project {
    let project = Project::new(name, &[("app.toml", description)]);
    for folder in ["src", "include"] {
        copy_folder(&tree().join(real).join(folder), &project.0.join(folder));
    }
    project
}

/// The things a part is built with, each in a place of its own. The
/// library's are named as the tree's own build installs them
/// (libraries/psibase/sdk/psibase-config.cmake: `${root}/include`,
/// `${root}/include/wasm32-psibase`, `${root}/include/psio/external`,
/// `${root}/lib`).
fn kit() -> Kit {
    Kit {
        toolchain: "/toolchain".into(),
        library: Library {
            headers: vec![
                "/psibase/include/wasm32-psibase".into(),
                "/psibase/include".into(),
                "/psibase/include/psio/external".into(),
            ],
            compiled: "/psibase/lib".into(),
            made_by: "made for a test".into(),
        },
        // (the choice to stop after the link; `optimised` names one)
        optimiser: None,
        // (no outside library taken; `with_outside` has one)
        outside: Vec::new(),
    }
}

/// The same, with an optimiser named.
fn optimised() -> Kit {
    Kit {
        optimiser: Some("/binaryen/bin/wasm-opt".into()),
        ..kit()
    }
}

/// The words of `text`, with the project's folder where `<project>` is
/// written.
fn words(text: &str, project: &Path) -> Vec<String> {
    text.split_whitespace()
        .map(|word| word.replace("<project>", &project.display().to_string()))
        .collect()
}

const COMPILER: &str = "/toolchain/bin/clang++";

/// What every compile begins with, and what follows the header folders.
const COMPILE_BEGINS: &str = "
    --target=wasm32-wasip1 --sysroot=/toolchain/share/wasi-sysroot
    -DPSIO_EXCEPTIONS_ENABLED=0 -DPSIO_HAVE_SIMDJSON=0
    -DPSIO_CODEC_ABORT_HANDLER=psibase_psio_codec_abort
    -DCOMPILING_SERVICE";
const LIBRARY_HEADERS: &str = "
    -I/psibase/include/wasm32-psibase -I/psibase/include -I/psibase/include/psio/external";
const COMPILE_ENDS: &str = "
    -std=c++23
    -msign-ext -mnontrapping-fptoint -mbulk-memory -mwide-arithmetic
    -fno-exceptions -DCOMPILING_WASM -mthread-model single -O3";

/// What every link begins with, the stack's size apart, what follows up
/// to the map, and what a service is linked with after its own objects.
const LINK_BEGINS: &str = "
    --target=wasm32-wasip1 --sysroot=/toolchain/share/wasi-sysroot
    -Wl,--stack-first -Wl,--entry,start -Wl,--export=called -Wl,--export=psibase_alloc";
const LINK_GOES_ON: &str = "
    -Wl,--no-merge-data-segments -nostdlib
    -msign-ext -mnontrapping-fptoint -mbulk-memory -mwide-arithmetic
    -Wl,--strip-all -Wl,--keep-section=target_features";
const LINKED_WITH: &str = "
    /psibase/lib/libpsibase-service-base.a
    /psibase/lib/libpsibase.a
    /psibase/lib/libpsibase-service-verbose-abort.a
    -lc++
    /psibase/lib/libc++abi-replacements.a
    /psibase/lib/libc-simple-malloc.a
    /psibase/lib/libpsibase-service-wasi-polyfill.a
    -lclang_rt.builtins";

/// THE COMMANDS OF THE SMALLEST REAL C++ SERVICE, every word of them:
/// one compile of its one source, given the project's own headers and
/// then the library's, and one link of the object with what a service is
/// linked with. As data, and as the text that is printed.
///
/// The link writes its map beside the objects. What it makes is named
/// as what it is: not optimised, and so not `service.wasm`.
#[test]
fn auth_any_in_cpp_is_one_compile_and_one_link() {
    let project = auth_any_in_cpp();
    let app = project.read();
    assert_eq!(app.project(), Some("auth-any-cpp"));
    assert_eq!(
        app.units[0].language,
        Language::Cpp {
            sources: vec!["src/AuthAny.cpp".to_string()]
        }
    );
    assert_eq!(app.units[0].own_headers.as_deref(), Some("include"));

    let all = commands(&project.0, &app, Path::new("/built"), &kit()).unwrap();
    let compile = words(
        &format!(
            "{COMPILE_BEGINS} -I<project>/include {LIBRARY_HEADERS} {COMPILE_ENDS}
             -o /built/objects/service/src/AuthAny.cpp.o -c <project>/src/AuthAny.cpp"
        ),
        &project.0,
    );
    let link = words(
        &format!(
            "{LINK_BEGINS} -Wl,-z,stack-size=8192 {LINK_GOES_ON}
             -Wl,-Map=/built/objects/service/link.map
             /built/objects/service/src/AuthAny.cpp.o
             -o /built/service.not-optimised.wasm {LINKED_WITH}"
        ),
        &project.0,
    );
    assert_eq!(
        all,
        [
            Command {
                role: Role::Service,
                does: Does::Compile {
                    source: "src/AuthAny.cpp".to_string()
                },
                program: COMPILER.into(),
                args: compile.clone(),
                makes: "/built/objects/service/src/AuthAny.cpp.o".into(),
            },
            Command {
                role: Role::Service,
                does: Does::Link,
                program: COMPILER.into(),
                args: link.clone(),
                makes: "/built/service.not-optimised.wasm".into(),
            },
        ]
    );
    assert_eq!(
        shown(&all),
        format!(
            "[service] src/AuthAny.cpp: {COMPILER} {}\n[service] link: {COMPILER} {}\n",
            compile.join(" "),
            link.join(" ")
        )
    );
}

/// WITH AN OPTIMISER NAMED THERE IS A THIRD COMMAND, by that program and
/// no other: what the link left in, the module out, with the
/// instructions a service may hold and the level of the tree's own
/// build. With none named there are the two, and no `service.wasm`.
#[test]
fn a_named_optimiser_is_the_third_command() {
    let project = in_cpp(
        "auth-any-optimised",
        AUTH_ANY_IN_CPP,
        "packages/system/AuthAny",
    );
    let app = project.read();
    let two = commands(&project.0, &app, Path::new("/built"), &kit()).unwrap();
    let all = commands(&project.0, &app, Path::new("/built"), &optimised()).unwrap();
    assert_eq!(all.len(), 3);
    assert_eq!(all[..2], two);
    assert!(two
        .iter()
        .all(|c| c.makes != Path::new("/built/service.wasm")));
    let args = words(
        "--enable-sign-ext --enable-nontrapping-float-to-int --enable-simd
         --enable-bulk-memory --enable-wide-arithmetic --enable-multivalue
         /built/service.not-optimised.wasm -O3 -o /built/service.wasm",
        &project.0,
    );
    assert_eq!(
        all[2],
        Command {
            role: Role::Service,
            does: Does::Optimise,
            program: "/binaryen/bin/wasm-opt".into(),
            args: args.clone(),
            makes: "/built/service.wasm".into(),
        }
    );
    assert_eq!(
        all[2].to_string(),
        format!(
            "[service] optimise: /binaryen/bin/wasm-opt {}",
            args.join(" ")
        )
    );
    // (what is optimised is what the link made)
    assert_eq!(all[1].makes, Path::new("/built/service.not-optimised.wasm"));
}

/// Each of the block's lines that names something, without `${suffix}`.
fn block(text: &str, begins: &str) -> Vec<String> {
    let rest = text
        .split(begins)
        .nth(1)
        .unwrap_or_else(|| panic!("no line {begins:?}"));
    rest.split(')')
        .next()
        .unwrap()
        .lines()
        .map(|line| line.trim().replace("${suffix}", ""))
        .filter(|line| !line.is_empty())
        .collect()
}

/// THE FLAGS ARE THE TREE'S OWN. Each is written once in this crate, as
/// a copy of lines of the tree's CMake files; here each copy is held to
/// its lines, so that a change there is seen here.
#[test]
fn the_flags_are_a_copy_of_the_trees_own() {
    let wasm = text_of("wasm/CMakeLists.txt");
    let library = text_of("libraries/psibase/CMakeLists.txt");
    let features = cpp::FEATURES.join(" ");

    // the compiler, the target and the C library it is given
    let toolchain = text_of("wasm/toolchain.cmake");
    assert!(toolchain.contains(&format!("set(triple {})", cpp::TARGET)));
    assert!(toolchain.contains("set(CMAKE_CXX_COMPILER_TARGET ${triple})"));
    assert!(
        text_of("CMakeLists.txt").contains("-DCMAKE_SYSROOT=${WASI_SDK_PREFIX}/share/wasi-sysroot")
    );
    assert_eq!(cpp::STANDARD, "-std=c++23");
    assert!(wasm.contains("set(CMAKE_CXX_STANDARD 23)"));
    assert!(wasm.contains("set(CMAKE_CXX_EXTENSIONS OFF)"));

    // how a source is compiled
    assert!(wasm.contains(&format!("set(WASM_FEATURES {features})")));
    assert!(wasm.contains(&format!(
        "target_compile_options(wasm-base INTERFACE ${{WASM_FEATURES}} {})",
        cpp::COMPILE.join(" ")
    )));
    assert!(library.contains(&format!(
        "target_compile_options(psibase-service-base${{suffix}} PUBLIC {})",
        cpp::SERVICE
    )));
    let psio: Vec<&str> = cpp::PSIO
        .iter()
        .map(|define| define.strip_prefix("-D").unwrap())
        .collect();
    assert!(text_of("libraries/CMakeLists.txt").contains(&format!(
        "target_compile_definitions(psio INTERFACE {} {}\n        {})",
        psio[0], psio[1], psio[2]
    )));

    // how a service is linked
    assert_eq!(
        block(
            &library,
            "target_link_options(psibase-service-base${suffix} PUBLIC"
        ),
        cpp::LINK_SERVICE
    );
    // Two words of the tree's line are not the link's here. With `-O3`
    // the linking compiler looks for a program `wasm-opt`, first where
    // `-B` says and then on PATH, and runs it on the module; here nothing
    // is taken from PATH, and the link is given neither word.
    assert_eq!(cpp::LINK, ["-Wl,--strip-all"]);
    assert!(wasm.contains(&format!(
        "target_link_options(wasm-base INTERFACE ${{WASM_FEATURES}} \
         -B${{ROOT_SOURCE_DIR}}/libraries/psibase/sdk/psibase- {} {} \
         -L${{ROOT_BINARY_DIR}}/wasm/deps/lib)",
        cpp::LINK.join(" "),
        cpp::OPTIMISED
    )));
    // The third command is given what the tree's script gives the
    // wasm-opt it runs, and the oldest that will do is the tree's.
    assert!(
        text_of("libraries/psibase/sdk/psibase-wasm-opt").contains(&format!(
            "\nfeatures=\"{}\"\n",
            cpp::OPTIMISER_FEATURES.join(" ")
        ))
    );
    assert_eq!(cpp::OPTIMISED, "-O3");
    assert!(wasm.contains(&format!(
        "\"wasm-opt (binaryen {} or newer) must be on PATH to build the services\"",
        cpp::OPTIMISER_AT_LEAST
    )));
    assert!(wasm.contains(&format!(
        "if(NOT CMAKE_MATCH_1 OR CMAKE_MATCH_1 LESS {})",
        cpp::OPTIMISER_AT_LEAST
    )));
    // (what the compiler tells the linker besides when it has found one,
    // which the tree's modules therefore have; the map is this build's)
    assert_eq!(cpp::KEEPS, "-Wl,--keep-section=target_features");
    assert_eq!((cpp::MAP, cpp::MAP_FILE), ("-Wl,-Map=", "link.map"));
    assert_eq!(cpp::NOT_OPTIMISED, ".not-optimised.wasm");

    // what a service is linked with, in the tree's order: auth-any is a
    // service with the tree's small allocator
    assert!(text_of("packages/system/AuthAny/CMakeLists.txt")
        .contains("add_system_service(\"${suffix}\" AuthAny src/AuthAny.cpp)"));
    assert!(text_of("packages/system/CMakeLists.txt").contains(
        "target_link_libraries(${name}${suffix} PUBLIC services_system${suffix} services_local \
         psibase-service-simple-malloc${suffix})"
    ));
    // (psibase-service-base brings psibase. In the tree psibase brings
    // OpenSSL's crypto and z besides, which are compiled outside the
    // build: here nothing compiled outside is linked, so neither is on
    // the line, and tests/kit.rs holds which sources leave the library.)
    assert!(library
        .contains("target_link_libraries(psibase-service-base${suffix} PUBLIC psibase${suffix})"));
    assert!(library.contains(
        "target_link_libraries(psibase${suffix} PUBLIC psio::psio rapidjson boost \
         OpenSSL::Crypto ZLIB::ZLIB "
    ));
    let mut linked = Vec::new();
    for line in block(
        &library,
        "target_link_libraries(psibase-service-simple-malloc${suffix} INTERFACE",
    ) {
        match line.as_str() {
            // every library is given by its path: no folder is searched
            "-L${ROOT_BINARY_DIR}/wasm/libraries/psibase" => {}
            "-lc++" => linked.push(Linked::Toolchain("c++")),
            // (the tree looks for this file in the toolchain's folder,
            // under two names; here the compiler is asked for it by name)
            "${LIBCLANG_RT_BUILTINS}" => linked.push(Linked::Toolchain("clang_rt.builtins")),
            "psibase-service-base" => linked.extend([
                Linked::Library("psibase-service-base"),
                Linked::Library("psibase"),
            ]),
            name => linked.push(Linked::Library(
                match cpp::LINKED
                    .iter()
                    .find(|linked| matches!(linked, Linked::Library(known) if *known == name))
                {
                    Some(Linked::Library(known)) => known,
                    _ => panic!("the tree links a service with `{name}`, which is not in LINKED"),
                },
            )),
        }
    }
    assert_eq!(linked, cpp::LINKED);
}

/// Every source of a part's place is compiled, in the order of their
/// names, each into an object named by its path; the link takes them in
/// that order. A part that says its own stack is linked with it, in the
/// place of the usual one. A project with no `include/` gives none. The
/// next part's commands follow, and its files are named for its kind.
#[test]
fn every_source_of_a_part_and_a_stack_of_its_own() {
    let project = Project::new(
        "several",
        &[
            (
                "app.toml",
                "account = \"x\"\n[service]\nstack-size = 32768\n[query]\nsource = \"asks.cpp\"\n",
            ),
            ("service/b.cpp", ""),
            ("service/a.cpp", ""),
            ("service/deep/c.cpp", ""),
            ("service/a.hpp", ""),
            ("asks.cpp", ""),
        ],
    );
    let app = project.read();
    let all = commands(&project.0, &app, Path::new("/built"), &kit()).unwrap();
    let did: Vec<(Role, &Does, String)> = all
        .iter()
        .map(|c| (c.role, &c.does, c.makes.display().to_string()))
        .collect();
    let compile = |source: &str| Does::Compile {
        source: source.to_string(),
    };
    assert_eq!(
        did,
        [
            (
                Role::Service,
                &compile("service/a.cpp"),
                "/built/objects/service/service/a.cpp.o".to_string()
            ),
            (
                Role::Service,
                &compile("service/b.cpp"),
                "/built/objects/service/service/b.cpp.o".to_string()
            ),
            (
                Role::Service,
                &compile("service/deep/c.cpp"),
                "/built/objects/service/service/deep/c.cpp.o".to_string()
            ),
            (
                Role::Service,
                &Does::Link,
                "/built/service.not-optimised.wasm".to_string()
            ),
            (
                Role::Query,
                &compile("asks.cpp"),
                "/built/objects/query/asks.cpp.o".to_string()
            ),
            (
                Role::Query,
                &Does::Link,
                "/built/query.not-optimised.wasm".to_string()
            ),
        ]
    );
    // no include/ in the project: the library's headers alone
    assert_eq!(
        all[2].args,
        words(
            &format!(
                "{COMPILE_BEGINS} {LIBRARY_HEADERS} {COMPILE_ENDS}
                 -o /built/objects/service/service/deep/c.cpp.o -c <project>/service/deep/c.cpp"
            ),
            &project.0
        )
    );
    // the service's own stack; the query service's is the usual one
    assert_eq!(
        all[3].args,
        words(
            &format!(
                "{LINK_BEGINS} -Wl,-z,stack-size=32768 {LINK_GOES_ON}
                 -Wl,-Map=/built/objects/service/link.map
                 /built/objects/service/service/a.cpp.o
                 /built/objects/service/service/b.cpp.o
                 /built/objects/service/service/deep/c.cpp.o
                 -o /built/service.not-optimised.wasm {LINKED_WITH}"
            ),
            &project.0
        )
    );
    assert!(all[5].args.contains(&"-Wl,-z,stack-size=8192".to_string()));
    // each part's map is with its own objects
    assert!(all[5]
        .args
        .contains(&"-Wl,-Map=/built/objects/query/link.map".to_string()));
}

/// An app of several languages: the commands are those of its C++ parts.
/// auth-delg has a Rust service, a query service that is one C++ file of
/// a folder that holds more, and a Rust plugin.
#[test]
fn auth_delegate_has_one_cpp_part_among_rust_ones() {
    let project = tree().join("packages/system/AuthDelegate");
    let app = read(&project).unwrap();
    let all = commands(&project, &app, Path::new("/built"), &kit()).unwrap();
    assert_eq!(all.len(), 2);
    assert_eq!(
        (all[0].role, &all[0].does),
        (
            Role::Query,
            &Does::Compile {
                source: "src/RAuthDelegate.cpp".to_string()
            }
        )
    );
    assert_eq!(
        all[0].args,
        words(
            &format!(
                "{COMPILE_BEGINS} -I<project>/include {LIBRARY_HEADERS} {COMPILE_ENDS}
                 -o /built/objects/query/src/RAuthDelegate.cpp.o -c <project>/src/RAuthDelegate.cpp"
            ),
            &project
        )
    );
    assert_eq!(
        (all[1].role, &all[1].does, all[1].makes.as_path()),
        (
            Role::Query,
            &Does::Link,
            Path::new("/built/query.not-optimised.wasm")
        )
    );
    // and none for an app with no C++ part
    let rust = tree().join("packages/system/AuthAny");
    assert_eq!(
        commands(&rust, &read(&rust).unwrap(), Path::new("/built"), &kit()).unwrap(),
        []
    );
}

const ONE_SERVICE: &[(&str, &str)] = &[
    ("app.toml", "account = \"x\"\n[service]\nsource = \"src\"\n"),
    ("src/x.cpp", ""),
    ("other/y.cpp", ""),
    ("srcs/z.cpp", ""),
];

/// What is said of a part that lists `sources`.
fn refused(name: &str, sources: &[&str]) -> String {
    let project = Project::new(name, ONE_SERVICE);
    let mut app = project.read();
    app.units[0].language = Language::Cpp {
        sources: sources.iter().map(|s| s.to_string()).collect(),
    };
    commands(&project.0, &app, Path::new("/built"), &kit()).unwrap_err()
}

/// A part with no source is not linked from nothing.
#[test]
fn a_part_with_no_source() {
    assert_eq!(
        refused("no-source", &[]),
        "[service] has no source: a C++ part is built from the .cpp files of its place, and \
         none of `src` is listed"
    );
}

/// A part is built from the files of its own place: a file of another
/// folder, of a folder whose name only begins the same, or reached by
/// stepping up, is not compiled into it.
#[test]
fn a_source_outside_the_parts_place() {
    for (case, source) in [
        "other/y.cpp",
        "srcs/z.cpp",
        "src/../other/y.cpp",
        "/src/x.cpp",
    ]
    .iter()
    .enumerate()
    {
        assert_eq!(
            refused(&format!("outside-{case}"), &["src/x.cpp", source]),
            format!(
                "[service] lists `{source}`, which is not a file of its place `src`: a part is \
                 built from the files of its own place and from no other"
            )
        );
    }
}

/// The outside library `z` as the build takes it from its archive
/// (tests/outside.rs): its tree unpacked below the folder of what is
/// built, its header folder, two sources and two defines.
fn taken() -> Taken {
    Taken {
        name: "z".to_string(),
        folder: "/built/outside/z-0123".into(),
        include: "/built/outside/z-0123/inc".into(),
        sources: vec!["src/a.c".to_string(), "src/sub/b.cpp".to_string()],
        defines: vec!["A=1".to_string(), "B".to_string()],
    }
}

fn with_outside() -> Kit {
    Kit {
        outside: vec![taken()],
        ..kit()
    }
}

const USES_Z: &str = "\
account = \"x\"
[service]
source = \"src\"
uses = [\"z\"]
stack-size = 32768

[lib.z]
handle = \"bafkreiepal7yko4ii55hmdpzzfr2h7xkr6qfomupkdv5xffhxzuinodczu\"
locations = [\"https://example.invalid/them/z/archive/0123.tar.gz\"]
include = \"inc\"
defines = [\"A=1\", \"B\"]
";

/// THE COMMANDS OF A PART THAT USES AN OUTSIDE LIBRARY, every word of
/// them. First the library: a compile of each of its sources, a `.c`
/// file by `clang` and with no language standard, each told the
/// library's defines and given the library's header folder and nothing
/// of psibase's, by the same instruction and compile words as any
/// source; then one `llvm-ar` that puts the objects into `libz.a` beside
/// the part's objects. Then the part's own source, given the library's
/// header folder after the project's own headers and before psibase's;
/// and the link, with the library by its path after the part's objects
/// and before what every service is linked with.
#[test]
fn a_part_with_an_outside_library_compiles_it_and_links_it() {
    let project = Project::new(
        "uses-outside",
        &[
            ("app.toml", USES_Z),
            ("src/x.cpp", ""),
            ("include/x.hpp", ""),
        ],
    );
    let app = project.read();
    let all = commands(&project.0, &app, Path::new("/built"), &with_outside()).unwrap();

    const TOLD: &str = "--target=wasm32-wasip1 --sysroot=/toolchain/share/wasi-sysroot
        -DA=1 -DB -I/built/outside/z-0123/inc";
    const AS_ANY_SOURCE: &str = "-msign-ext -mnontrapping-fptoint -mbulk-memory
        -mwide-arithmetic -fno-exceptions -DCOMPILING_WASM -mthread-model single -O3";
    let c = words(
        &format!(
            "{TOLD} {AS_ANY_SOURCE} -o /built/objects/service/lib/z/src/a.c.o
             -c /built/outside/z-0123/src/a.c"
        ),
        &project.0,
    );
    let cpp = words(
        &format!(
            "{TOLD} -std=c++23 {AS_ANY_SOURCE} -o /built/objects/service/lib/z/src/sub/b.cpp.o
             -c /built/outside/z-0123/src/sub/b.cpp"
        ),
        &project.0,
    );
    let archive = words(
        "rcs /built/objects/service/libz.a /built/objects/service/lib/z/src/a.c.o
         /built/objects/service/lib/z/src/sub/b.cpp.o",
        &project.0,
    );
    let compile = words(
        &format!(
            "{COMPILE_BEGINS} -I<project>/include -I/built/outside/z-0123/inc {LIBRARY_HEADERS}
             {COMPILE_ENDS} -o /built/objects/service/src/x.cpp.o -c <project>/src/x.cpp"
        ),
        &project.0,
    );
    let link = words(
        &format!(
            "{LINK_BEGINS} -Wl,-z,stack-size=32768 {LINK_GOES_ON}
             -Wl,-Map=/built/objects/service/link.map
             /built/objects/service/src/x.cpp.o
             -o /built/service.not-optimised.wasm /built/objects/service/libz.a {LINKED_WITH}"
        ),
        &project.0,
    );
    let command = |does: Does, program: &str, args: &[String], makes: &str| Command {
        role: Role::Service,
        does,
        program: program.into(),
        args: args.to_vec(),
        makes: makes.into(),
    };
    let of_z = |source: &str| Does::CompileOutside {
        library: "z".to_string(),
        source: source.to_string(),
    };
    assert_eq!(
        all,
        [
            command(
                of_z("src/a.c"),
                "/toolchain/bin/clang",
                &c,
                "/built/objects/service/lib/z/src/a.c.o"
            ),
            command(
                of_z("src/sub/b.cpp"),
                COMPILER,
                &cpp,
                "/built/objects/service/lib/z/src/sub/b.cpp.o"
            ),
            command(
                Does::Archive {
                    library: "z".to_string()
                },
                "/toolchain/bin/llvm-ar",
                &archive,
                "/built/objects/service/libz.a"
            ),
            command(
                Does::Compile {
                    source: "src/x.cpp".to_string()
                },
                COMPILER,
                &compile,
                "/built/objects/service/src/x.cpp.o"
            ),
            command(
                Does::Link,
                COMPILER,
                &link,
                "/built/service.not-optimised.wasm"
            ),
        ]
    );
    assert_eq!(
        shown(&all),
        format!(
            "[service] z: src/a.c: /toolchain/bin/clang {}\n\
             [service] z: src/sub/b.cpp: {COMPILER} {}\n\
             [service] z: archive: /toolchain/bin/llvm-ar {}\n\
             [service] src/x.cpp: {COMPILER} {}\n\
             [service] link: {COMPILER} {}\n",
            c.join(" "),
            cpp.join(" "),
            archive.join(" "),
            compile.join(" "),
            link.join(" ")
        )
    );

    // Planned without the library taken: refused, not built without it.
    assert_eq!(
        commands(&project.0, &app, Path::new("/built"), &kit()).unwrap_err(),
        "[service] uses z, and no library of that name was taken from its archive: a part's \
         commands are planned with every outside library it uses"
    );
}

/// verify-k1 in C++, as its folder describes it: libsecp256k1's three
/// sources, each compiled by `clang` and told the four defines; its
/// library; the service's one source, given the library's header folder;
/// and the link, with the stack the description says.
#[test]
fn verify_k1_in_cpp_compiles_libsecp256k1_and_links_it() {
    let project = tree().join("packages/system/VerifyK1");
    let app = read(&project).unwrap();
    let with = Kit {
        outside: vec![Taken {
            name: "secp256k1".to_string(),
            folder: "/built/outside/secp256k1".into(),
            include: "/built/outside/secp256k1/include".into(),
            sources: vec![
                "src/secp256k1.c".to_string(),
                "src/precomputed_ecmult.c".to_string(),
                "src/precomputed_ecmult_gen.c".to_string(),
            ],
            defines: vec![
                "ECMULT_WINDOW_SIZE=8".to_string(),
                "COMB_BLOCKS=2".to_string(),
                "COMB_TEETH=5".to_string(),
                "USE_FORCE_WIDEMUL_INT128=1".to_string(),
            ],
        }],
        ..kit()
    };
    let all = commands(&project, &app, Path::new("/built"), &with).unwrap();
    let labels: Vec<String> = all.iter().map(Command::label).collect();
    assert_eq!(
        labels,
        [
            "[service] secp256k1: src/secp256k1.c",
            "[service] secp256k1: src/precomputed_ecmult.c",
            "[service] secp256k1: src/precomputed_ecmult_gen.c",
            "[service] secp256k1: archive",
            "[service] src/VerifyK1.cpp",
            "[service] link",
        ]
    );
    for of_the_library in &all[..3] {
        assert_eq!(of_the_library.program, Path::new("/toolchain/bin/clang"));
        assert_eq!(
            of_the_library.args[2..7],
            [
                "-DECMULT_WINDOW_SIZE=8",
                "-DCOMB_BLOCKS=2",
                "-DCOMB_TEETH=5",
                "-DUSE_FORCE_WIDEMUL_INT128=1",
                "-I/built/outside/secp256k1/include"
            ]
        );
        // (nothing of psibase's: not its headers and not what it is told)
        assert!(of_the_library
            .args
            .iter()
            .all(|word| !word.contains("psibase") && !word.contains("PSIO")));
    }
    let own = &all[4].args;
    let at = |word: &str| own.iter().position(|w| w == word).unwrap();
    assert!(
        at(&format!("-I{}", project.join("include").display()))
            < at("-I/built/outside/secp256k1/include")
    );
    assert!(at("-I/built/outside/secp256k1/include") < at("-I/psibase/include"));
    let link = &all[5].args;
    assert!(link.contains(&"-Wl,-z,stack-size=32768".to_string()));
    let at = |word: &str| link.iter().position(|w| w == word).unwrap();
    assert!(at("-o") < at("/built/objects/service/libsecp256k1.a"));
    assert!(
        at("/built/objects/service/libsecp256k1.a") < at("/psibase/lib/libpsibase-service-base.a")
    );
}

/// NOT BUILT YET, and refused in words, not built without it: an outside
/// library whose headers are asked for under another name (verify-br1's
/// BearSSL is the real one), and a library that is a folder of the
/// project. Refused by the description alone, whatever was taken.
#[test]
fn a_library_that_is_not_built_yet() {
    let project = tree().join("packages/system/VerifyBr1");
    let app = read(&project).unwrap();
    for with in [kit(), with_outside()] {
        assert_eq!(
            commands(&project, &app, Path::new("/built"), &with).unwrap_err(),
            "[service] uses bearssl, whose headers are asked for as <bearssl/...> (include-as): \
             an outside library is built so far only where its headers are asked for as they \
             lie in its header folder, and the part is not built without it"
        );
    }
    assert_eq!(
        cpp::built_so_far(&app),
        commands(&project, &app, Path::new("/built"), &kit()).map(|_| ())
    );

    let project = Project::new(
        "uses-own-library",
        &[
            (
                "app.toml",
                "account = \"x\"\n[service]\nsource = \"src\"\nuses = [\"own\"]\n",
            ),
            ("src/x.cpp", ""),
            ("libraries/own/own.cpp", ""),
        ],
    );
    assert_eq!(
        commands(&project.0, &project.read(), Path::new("/built"), &kit()).unwrap_err(),
        "[service] uses own, a library of the project (libraries/own/): of the libraries a C++ \
         part names only an outside one is built so far, and the part is not built without it"
    );
}

/// Of C++ parts, a service is what is built so far: one whose module a
/// deploy sets as an account's code. The others are linked with other
/// things, and are refused until they are built as they are today.
#[test]
fn a_cpp_part_that_is_not_a_service_is_not_built_yet() {
    for (kind, folder) in [("nodelocal", "nodelocal"), ("plugin", "client-plugin")] {
        let project = Project::new(
            &format!("not-a-service-{kind}"),
            &[
                (
                    "app.toml",
                    &format!("account = \"x\"\n[service]\n[{kind}]\n"),
                ),
                ("service/x.cpp", ""),
                (&format!("{folder}/n.cpp"), ""),
            ],
        );
        assert_eq!(
            commands(&project.0, &project.read(), Path::new("/built"), &kit()).unwrap_err(),
            format!(
                "[{kind}] is written in C++: of C++ parts only a service whose module is set as \
                 code is built so far ([service], [query], [index.N], [validate])"
            )
        );
    }
}

/// The text is one a shell takes as the command that was meant: a word
/// a shell would split or read is in quotes.
#[test]
fn a_word_a_shell_would_read_is_quoted() {
    let command = Command {
        role: Role::Index(2),
        does: Does::Link,
        program: "/tool chain/bin/clang++".into(),
        args: vec![
            "-I/my app/include".to_string(),
            "-DSAID=it's".to_string(),
            "-Wl,--entry,start".to_string(),
            "$HOME/a.o".to_string(),
            String::new(),
        ],
        makes: "/built/index2.wasm".into(),
    };
    assert_eq!(
        shown(&[command]),
        "[index.2] link: '/tool chain/bin/clang++' '-I/my app/include' '-DSAID=it'\\''s' \
         -Wl,--entry,start '$HOME/a.o' ''\n"
    );
}

// ---- running a command ---------------------------------------------------------

/// A program made for one test: a script, in the test's own project. (It
/// is run at once, by a test that is one thread of several: tests/script
/// says how it is written.)
fn program(project: &Project, name: &str, text: &str) -> PathBuf {
    let path = project.0.join(name);
    script::write(&path, text);
    path
}

/// Writes each word it was given on a line of the file that follows
/// `-o`, and says a warning.
const WRITES_ITS_WORDS: &str = "#!/bin/sh
out=
prev=
for word in \"$@\"; do [ \"$prev\" = -o ] && out=$word; prev=$word; done
printf '%s\\n' \"$@\" > \"$out\"
echo 'warning: said by the program' >&2
";

/// A COMMAND IS RUN AS IT IS WRITTEN: the program, and each word as it
/// is, with no shell between. The folder of what it makes is made first.
/// What the program said is given back.
#[test]
fn a_command_is_run_as_it_is_written() {
    let project = Project::new("run", &[("app.toml", "")]);
    let made = project.0.join("built/objects/service/src/a b.cpp.o");
    let command = Command {
        role: Role::Service,
        does: Does::Compile {
            source: "src/a b.cpp".to_string(),
        },
        program: program(&project, "compiler", WRITES_ITS_WORDS),
        args: vec![
            "-DSAID=it's $HOME".to_string(),
            "-o".to_string(),
            made.display().to_string(),
            "-c".to_string(),
            "src/a b.cpp".to_string(),
        ],
        makes: made.clone(),
    };
    assert_eq!(run(&command).unwrap(), "warning: said by the program\n");
    assert_eq!(
        fs::read_to_string(&made).unwrap(),
        format!(
            "-DSAID=it's $HOME\n-o\n{}\n-c\nsrc/a b.cpp\n",
            made.display()
        )
    );

    // A program that ends well and leaves nothing: the file that was
    // there from the run before does not pass for its work.
    let nothing = Command {
        program: program(&project, "nothing", "#!/bin/sh\nexit 0\n"),
        ..command.clone()
    };
    assert_eq!(
        run(&nothing).unwrap_err(),
        format!(
            "[service] src/a b.cpp failed: the command ended well and left no {}. The \
             command:\n{nothing}",
            made.display()
        )
    );
    assert!(!made.exists());
}

/// A command that fails is the fault, with the command and what the
/// program said. So is a program that is not there.
#[test]
fn a_command_that_fails_says_what_was_said() {
    let project = Project::new("run-fails", &[("app.toml", "")]);
    let command = Command {
        role: Role::Query,
        does: Does::Compile {
            source: "src/a.cpp".to_string(),
        },
        program: program(
            &project,
            "compiler",
            "#!/bin/sh\necho 'src/a.cpp:3:1: error: no' >&2\nexit 3\n",
        ),
        args: vec!["-c".to_string(), "src/a.cpp".to_string()],
        makes: project.0.join("built/a.o"),
    };
    assert_eq!(
        run(&command).unwrap_err(),
        format!(
            "[query] src/a.cpp failed: the command ended with exit status: 3. The command, and \
             what it said:\n{command}\nsrc/a.cpp:3:1: error: no"
        )
    );
    assert!(command.to_string().ends_with("/compiler -c src/a.cpp"));

    let gone = Command {
        does: Does::Link,
        program: project.0.join("no-such-program"),
        ..command.clone()
    };
    let said = run(&gone).unwrap_err();
    assert!(
        said.starts_with(&format!(
            "[query] link: {} could not be run (",
            gone.program.display()
        )) && said.ends_with("). Nothing was made"),
        "{said}"
    );
}

// ---- which optimiser is one ------------------------------------------------------

/// THE OPTIMISER IS ASKED WHAT IT IS before it is given a module: a
/// Binaryen older than the tree's own build takes cannot read a service,
/// and is refused in words. So is a program that is not there, or is not
/// one.
#[test]
fn an_optimiser_is_one_that_is_new_enough() {
    let project = Project::new("optimiser", &[("app.toml", "")]);
    let says = |text: &str| {
        program(
            &project,
            "wasm-opt",
            &format!("#!/bin/sh\n[ \"$1\" = --version ] && echo '{text}'\n"),
        )
    };
    let refused = |program: &Path, why: &str| {
        format!(
            "{} is not an optimiser this build can use: {why}. Name Binaryen's wasm-opt (133 \
             or newer), the program itself, with --wasm-opt or in APP_BUILD_WASM_OPT",
            program.display()
        )
    };
    let old = "older versions cannot read the wide-arithmetic instructions services are \
               compiled with";

    for good in ["wasm-opt version 133 (version_133)", "wasm-opt version 140"] {
        assert_eq!(optimiser_is(&says(good)).unwrap(), good);
    }
    for bad in [
        "wasm-opt version 132 (version_132)",
        "wasm-opt version 99",
        "hello",
    ] {
        let program = says(bad);
        assert_eq!(
            optimiser_is(&program).unwrap_err(),
            refused(
                &program,
                &format!(
                    "asked for its version it says '{bad}', and Binaryen 133 or newer is \
                     required: {old}"
                )
            )
        );
    }
    let gone = project.0.join("no-such-program");
    let said = optimiser_is(&gone).unwrap_err();
    assert!(
        said.starts_with(&format!(
            "{} is not an optimiser this build can use: it could not be run (",
            gone.display()
        )),
        "{said}"
    );
}

// ---- what a part asks for ------------------------------------------------------

/// The line of a file of the tree that is `line`, from 1.
fn line_of(file: &str, line: &str) -> usize {
    1 + text_of(file)
        .lines()
        .position(|l| l == line)
        .unwrap_or_else(|| panic!("{file} has no line {line:?}"))
}

fn not_of_the_base(kind: &str, asked: &str, at: &str, line: usize) -> String {
    format!(
        "[{kind}] asks for <{asked}> ({at} line {line}), the interface of a service that is not \
         of the base: no folder of the kit's `services` holds it (libraries/psibase/kit.toml), \
         and the project's own headers do not. The interface of another service is given when \
         the project has a lock (gofractally/psibase#3422, step 7)"
    )
}

/// A PART IS GIVEN THE INTERFACES OF THE BASE SERVICES AND NO OTHER.
/// auth-any asks for two of them (Transact's and StagedTx's) and is
/// taken; so are auth-delg's query service and verify-br1.
#[test]
fn auth_any_asks_for_the_base_only() {
    let psibase = tree();
    let kit = kit::read(&psibase).unwrap();
    assert!(text_of("packages/system/AuthAny/src/AuthAny.cpp")
        .contains("#include <services/system/StagedTx.hpp>"));
    assert!(kit
        .services
        .contains(&"packages/system/StagedTx/service/cpp/include".to_string()));

    // (a folder of this test's own: tests run at one time)
    let project = in_cpp("auth-any-asks", AUTH_ANY_IN_CPP, "packages/system/AuthAny");
    assert_eq!(
        asks_for_the_base_only(&project.0, &project.read(), &kit, &psibase),
        Ok(())
    );
    for real in ["packages/system/AuthDelegate", "packages/system/VerifyBr1"] {
        let project = psibase.join(real);
        assert_eq!(
            asks_for_the_base_only(&project, &read(&project).unwrap(), &kit, &psibase),
            Ok(())
        );
    }
}

/// A part that asks for the interface of a service outside the base is
/// refused in words, before any compiler is run. http-server's service
/// asks for Sites' itself. And a part that asks for an interface of the
/// base that asks for one outside it: the refusal names the line in
/// psibase's own header. No interface of the tree's base asks so, so the
/// base of that case is a folder of this test's own. (Transact's service
/// was the real part that asked so, until it took the billing interface
/// in its place. It asks for the base only now, and the last lines here
/// hold it to that.)
#[test]
fn a_part_that_asks_for_a_service_outside_the_base() {
    let psibase = tree();
    let kit = kit::read(&psibase).unwrap();

    let project = in_cpp(
        "http-server",
        "account = \"http-server\"\nname = \"http-server-cpp\"\n\
         [service]\nsource = \"src/HttpServer.cpp\"\n",
        "packages/system/HttpServer",
    );
    assert_eq!(
        asks_for_the_base_only(&project.0, &project.read(), &kit, &psibase).unwrap_err(),
        not_of_the_base(
            "service",
            "services/user/Sites.hpp",
            "src/HttpServer.cpp",
            line_of(
                "packages/system/HttpServer/src/HttpServer.cpp",
                "#include <services/user/Sites.hpp>"
            )
        )
    );

    let project = Project::new(
        "asks-through",
        &[
            (
                "app.toml",
                "account = \"through\"\nname = \"through-cpp\"\n\
                 [service]\nsource = \"src/part.cpp\"\n",
            ),
            ("src/part.cpp", "#include <services/near/Near.hpp>\n"),
        ],
    );
    let base = Project::new(
        "asks-through-base",
        &[(
            "interfaces/services/near/Near.hpp",
            "#pragma once\n#include <services/far/Far.hpp>\n",
        )],
    );
    let mut small = kit.clone();
    small.services = vec!["interfaces".to_string()];
    assert_eq!(
        asks_for_the_base_only(&project.0, &project.read(), &small, &base.0).unwrap_err(),
        not_of_the_base(
            "service",
            "services/far/Far.hpp",
            "psibase's interfaces/services/near/Near.hpp",
            2
        )
    );

    let project = Project::new(
        "asks-invite",
        &[
            (
                "app.toml",
                "account = \"asksinvite\"\nname = \"asks-invite-cpp\"\n\
                 [service]\nsource = \"src/part.cpp\"\n",
            ),
            (
                "src/part.cpp",
                "#include <services/local/XSignupAsksInvite.hpp>\n",
            ),
        ],
    );
    assert_eq!(
        asks_for_the_base_only(&project.0, &project.read(), &kit, &psibase),
        Ok(())
    );

    // Transact's own service, as it is in the tree, asks for the base
    // only: the billing interface is a header of its own, and it names
    // no billing service.
    let project = in_cpp(
        "transact",
        "account = \"transact\"\nname = \"transact-cpp\"\n\
         [service]\nsource = \"src/Transact.cpp\"\n",
        "packages/system/Transact",
    );
    assert_eq!(
        asks_for_the_base_only(&project.0, &project.read(), &kit, &psibase),
        Ok(())
    );
}
