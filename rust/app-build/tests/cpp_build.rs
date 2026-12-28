//! The whole build of an app's C++ parts: every place it takes a thing
//! from is named or the build refuses; what can be refused is refused
//! before a compiler is run; and then the library, the part's commands
//! and the optimiser are run, each said first.
//!
//! No compiler and no optimiser is run by these tests, and none is
//! looked for: the toolchain, the psibase tree and the optimiser are the
//! small ones of tests/fake, and the environment is never read (a test
//! says what each variable holds). tests/real.rs runs the real ones.

mod fake;
mod packed;
mod script;

use app_build::cpp::{self, asks_for_the_base_only};
use app_build::cpp_build::{build, places, Given, Made, Places};
use app_build::{kit, outside, read, Role};
use fake::Set;
use packed::{Entry, OF_A_COMMIT};
use std::ffi::OsString;
use std::fs;
use std::path::{Path, PathBuf};

// ---- every place is named ---------------------------------------------------------

/// Every variable names its place.
fn all_named(name: &str) -> Option<OsString> {
    match name {
        "WASI_SDK_PREFIX" => Some("/v/toolchain".into()),
        "APP_BUILD_PSIBASE" => Some("/v/psibase".into()),
        "APP_BUILD_BOOST" => Some("/v/boost".into()),
        "APP_BUILD_CACHE" => Some("/v/cache".into()),
        "APP_BUILD_ARCHIVES" => Some("/v/archives".into()),
        "APP_BUILD_WASM_OPT" => Some("/v/bin/wasm-opt".into()),
        _ => None,
    }
}

/// EVERY PLACE IS NAMED, by the command's option or else by its variable;
/// the option is the one that is taken where both name one.
#[test]
fn a_place_is_the_one_that_is_named() {
    assert_eq!(
        places(&Given::default(), &all_named).unwrap(),
        Places {
            toolchain: "/v/toolchain".into(),
            psibase: "/v/psibase".into(),
            boost: "/v/boost".into(),
            cache: "/v/cache".into(),
            archives: Some("/v/archives".into()),
            optimiser: Some("/v/bin/wasm-opt".into()),
        }
    );
    let given = Given::from_words(&[
        "--toolchain",
        "/o/toolchain",
        "--psibase",
        "/o/psibase",
        "--jobs",
        "3",
        "--boost",
        "/o/boost",
        "--cache",
        "/o/cache",
        "--archives",
        "/o/archives",
        "--wasm-opt",
        "/o/wasm-opt",
    ])
    .unwrap();
    assert_eq!(given.jobs, Some(3));
    let named = Places {
        toolchain: "/o/toolchain".into(),
        psibase: "/o/psibase".into(),
        boost: "/o/boost".into(),
        cache: "/o/cache".into(),
        archives: Some("/o/archives".into()),
        optimiser: Some("/o/wasm-opt".into()),
    };
    assert_eq!(places(&given, &all_named).unwrap(), named);
    assert_eq!(places(&given, &|_| None).unwrap(), named);
    assert_eq!(Given::from_words(&[]).unwrap(), Given::default());
}

/// A PLACE THAT IS NAMED NOWHERE STOPS THE BUILD, in words that say how
/// to name it. Nothing is looked for in its place, and no folder is
/// chosen for the one who builds: not for the cache either.
///
/// The folder of the archives alone is asked only where a part uses an
/// outside library: named nowhere, it is no place, and that is refused
/// by the build that needs it (below), not here.
#[test]
fn a_place_that_is_not_named() {
    let without = |gone: &'static str| {
        move |name: &str| {
            if name == gone {
                None
            } else {
                all_named(name)
            }
        }
    };
    for (variable, said) in [
        (
            "WASI_SDK_PREFIX",
            "no toolchain is named: a C++ part is compiled by the clang++ of a WASI SDK, and \
             nothing says where that SDK is. Name its folder (the one that holds bin/clang++) \
             with --toolchain or in WASI_SDK_PREFIX. No other place is tried",
        ),
        (
            "APP_BUILD_PSIBASE",
            "no psibase source tree is named: psibase's own library is compiled from its \
             sources, and nothing says where they are. Name the tree's folder (the one that \
             holds libraries/psibase/kit.toml) with --psibase or in APP_BUILD_PSIBASE. No other \
             place is tried",
        ),
        (
            "APP_BUILD_BOOST",
            "no Boost is named: psibase's headers ask for Boost's, and nothing says where they \
             are. Name the folder of an unpacked Boost (the one that holds `boost`) with \
             --boost or in APP_BUILD_BOOST. It is never searched for",
        ),
        (
            "APP_BUILD_CACHE",
            "no cache is named: psibase's library is compiled once and kept, and nothing says \
             in which folder. Name one with --cache or in APP_BUILD_CACHE. No folder is chosen \
             for you",
        ),
        (
            "APP_BUILD_WASM_OPT",
            "no optimiser is named: a module is optimised by Binaryen's wasm-opt (133 or \
             newer), which is not of the toolchain, and nothing says where it is. Name the \
             program itself with --wasm-opt or in APP_BUILD_WASM_OPT. It is never taken from \
             PATH. Or say --not-optimised: then the build stops after the link, and what it \
             leaves is named <kind>.not-optimised.wasm and is not what a deploy takes",
        ),
    ] {
        assert_eq!(
            places(&Given::default(), &without(variable)).unwrap_err(),
            said,
            "{variable}"
        );
    }
    // (a name that is empty names nothing)
    let empty = |name: &str| match name {
        "APP_BUILD_CACHE" => Some(OsString::new()),
        name => all_named(name),
    };
    assert!(places(&Given::default(), &empty)
        .unwrap_err()
        .starts_with("no cache is named: "));

    for unnamed in [None, Some(OsString::new())] {
        let variable = |name: &str| match name {
            "APP_BUILD_ARCHIVES" => unnamed.clone(),
            name => all_named(name),
        };
        assert_eq!(
            places(&Given::default(), &variable).unwrap(),
            Places {
                archives: None,
                ..places(&Given::default(), &all_named).unwrap()
            }
        );
    }
}

/// THE PLAIN CHOICE to stop after the link is said in so many words, and
/// then no optimiser is taken, whatever the variable names. Said
/// together with an optimiser it is refused, and so is a word that is no
/// option.
#[test]
fn the_choice_to_stop_after_the_link_and_what_is_no_option() {
    let given = Given::from_words(&["--not-optimised"]).unwrap();
    assert_eq!(places(&given, &all_named).unwrap().optimiser, None);
    assert_eq!(
        places(&given, &|name| all_named(name)).unwrap().optimiser,
        None
    );

    let both = Given::from_words(&["--wasm-opt", "/o/wasm-opt", "--not-optimised"]).unwrap();
    assert_eq!(
        places(&both, &all_named).unwrap_err(),
        "--wasm-opt and --not-optimised are both said: the one names the optimiser, the other \
         is the choice to run none"
    );

    assert_eq!(
        Given::from_words(&["--cache", "/c", "--fast"]).unwrap_err(),
        "`--fast` is not an option of build-cpp. Its options: --toolchain, --psibase, --boost, \
         --cache, --archives, --wasm-opt, --not-optimised, --jobs"
    );
    for words in [&["--cache"][..], &["--cache", "--jobs", "2"]] {
        assert_eq!(
            Given::from_words(words).unwrap_err(),
            "--cache is followed by what it names"
        );
    }
    for words in [&["--jobs"][..], &["--jobs", "0"], &["--jobs", "many"]] {
        assert_eq!(
            Given::from_words(words).unwrap_err(),
            "--jobs is followed by how many compilers may run at one time: a number, 1 or more"
        );
    }
}

// ---- the whole build --------------------------------------------------------------

const ASKS_THE_BASE: &str = "// x\n#include <services/One.hpp>\n";

/// A set with PSIO at its pin, a project of one service, and where each
/// thing is; `optimiser` as the test has it.
fn whole(name: &str, text: &str, optimiser: Option<PathBuf>) -> (Set, PathBuf, Places) {
    let set = Set::new(&format!("whole-{name}"));
    set.pin_psio();
    let project = set.project(text);
    let places = Places {
        toolchain: set.at("toolchain"),
        psibase: set.at("tree"),
        boost: set.at("boost"),
        cache: set.at("cache"),
        // (named by the test that has an outside library)
        archives: None,
        optimiser,
    };
    (set, project, places)
}

/// A C++ SERVICE IS BUILT WHOLE: the library is made, the part's source
/// is compiled, the objects are linked and the module is optimised, each
/// command said before it is run, the optimiser's with every word. The
/// module is `service.wasm`, and it is what the optimiser made of what
/// the link left.
///
/// WITH THE CHOICE TO STOP AFTER THE LINK no optimiser is run, the
/// module of the build before does not stay to pass for this build's,
/// and what is left is named and shown as not optimised.
#[test]
fn a_cpp_service_is_built_whole() {
    let (set, project, mut places) = whole("built", ASKS_THE_BASE, None);
    let optimiser = set.optimiser("wasm-opt version 133 (version_133)\n");
    places.optimiser = Some(optimiser.clone());
    let app = read(&project).unwrap();
    let built = set.at("built");

    let mut said: Vec<String> = Vec::new();
    let made = build(&project, &app, &built, &places, 2, &mut |line| {
        said.push(line.to_string())
    })
    .unwrap_or_else(|said| panic!("{said}"));
    assert_eq!(
        made,
        [Made {
            role: Role::Service,
            module: built.join("service.wasm"),
            optimised: true
        }]
    );
    assert_eq!(
        made[0].to_string(),
        built.join("service.wasm").display().to_string()
    );
    let linked = format!("linked:\nby clang++\n{ASKS_THE_BASE}");
    assert_eq!(set.read("built/service.not-optimised.wasm"), linked);
    assert_eq!(
        set.read("built/service.wasm"),
        format!("optimised:\n{linked}")
    );

    // what was said: the library's commands, the line that says what
    // the library is and who made it, then the part's three
    let plan = set.plan();
    let [library, compile, link, optimise] = &said[said.len() - 4..] else {
        panic!()
    };
    assert_eq!(
        *library,
        format!(
            "[library] {} ({}): 5 of 5 sources compiled now, the others kept",
            plan.folder.display(),
            plan.made_by()
        )
    );
    assert!(compile.starts_with("[service] src/x.cpp: "), "{compile}");
    assert!(link.starts_with("[service] link: "), "{link}");
    assert!(link.contains(&format!(" {}/libpsibase.a ", plan.folder.display())));
    assert_eq!(
        *optimise,
        format!(
            "[service] optimise: {} --enable-sign-ext --enable-nontrapping-float-to-int \
             --enable-simd --enable-bulk-memory --enable-wide-arithmetic --enable-multivalue \
             {built}/service.not-optimised.wasm -O3 -o {built}/service.wasm",
            optimiser.display(),
            built = built.display()
        )
    );
    assert_eq!(said.len(), 1 + 5 + 7 + 4);

    // STOPPED AFTER THE LINK, with the same cache
    places.optimiser = None;
    let mut said: Vec<String> = Vec::new();
    let made = build(&project, &app, &built, &places, 2, &mut |line| {
        said.push(line.to_string())
    })
    .unwrap();
    assert_eq!(
        made,
        [Made {
            role: Role::Service,
            module: built.join("service.not-optimised.wasm"),
            optimised: false
        }]
    );
    assert_eq!(
        made[0].to_string(),
        format!(
            "{}/service.not-optimised.wasm  NOT OPTIMISED: not what a deploy takes",
            built.display()
        )
    );
    assert!(!built.join("service.wasm").exists());
    assert_eq!(set.read("built/service.not-optimised.wasm"), linked);
    // (the library was kept; the part's two commands and no third)
    assert_eq!(said.len(), 3, "{said:#?}");
    assert!(said[0].ends_with(": 0 of 5 sources compiled now, the others kept"));
    assert!(said.iter().all(|line| !line.contains("optimise:")));
}

/// WHAT CAN BE REFUSED IS REFUSED BEFORE ANYTHING IS COMPILED: an
/// optimiser that is too old or is not there, a PSIO that is not at its
/// pin, a Boost of another version, and a part that asks for the
/// interface of a service outside the base. Each in the words of the
/// check itself; no compiler was run, and the cache was not made.
#[test]
fn nothing_is_compiled_for_a_build_that_is_refused() {
    let nothing_ran = |set: &Set| {
        assert_eq!(set.compiled(), [""; 0]);
        assert!(!set.at("cache").exists());
        assert!(!set.at("built").exists());
    };
    let refused = |set: &Set, project: &PathBuf, places: &Places| {
        let app = read(project).unwrap();
        build(project, &app, &set.at("built"), places, 2, &mut |line| {
            panic!("said: {line}")
        })
        .unwrap_err()
    };

    // the optimiser: too old, and not there
    let (set, project, mut places) = whole("refused-optimiser", ASKS_THE_BASE, None);
    let old = set.optimiser("wasm-opt version 132 (version_132)\n");
    places.optimiser = Some(old.clone());
    assert_eq!(
        refused(&set, &project, &places),
        cpp::optimiser_is(&old).unwrap_err()
    );
    assert!(refused(&set, &project, &places).contains("says 'wasm-opt version 132 (version_132)'"));
    places.optimiser = Some(set.at("binaryen/bin/none"));
    assert!(refused(&set, &project, &places).contains("it could not be run ("));
    nothing_ran(&set);

    // PSIO with a file changed
    let (set, project, places) = whole("refused-psio", ASKS_THE_BASE, None);
    set.write("tree/psio/include/psio/x.hpp", "// mine\n");
    let description = kit::read(&set.at("tree")).unwrap();
    let said = refused(&set, &project, &places);
    assert!(said.starts_with("PSIO is not at its pin: "), "{said}");
    assert_eq!(
        said,
        kit::psio_is_at_its_pin(&set.at("tree"), &description).unwrap_err()
    );
    nothing_ran(&set);

    // another Boost
    let (set, project, places) = whole("refused-boost", ASKS_THE_BASE, None);
    set.write(
        "boost/boost/version.hpp",
        "#define BOOST_LIB_VERSION \"1_80\"\n",
    );
    let description = kit::read(&set.at("tree")).unwrap();
    assert_eq!(
        refused(&set, &project, &places),
        kit::boost_is(&set.at("boost"), &description).unwrap_err()
    );
    nothing_ran(&set);

    // a part that asks for a service outside the base
    let (set, project, places) = whole(
        "refused-asks",
        "#include <services/One.hpp>\n#include <services/Other.hpp>\n",
        None,
    );
    let description = kit::read(&set.at("tree")).unwrap();
    let said = refused(&set, &project, &places);
    assert!(
        said.starts_with("[service] asks for <services/Other.hpp> (src/x.cpp line 2), "),
        "{said}"
    );
    assert_eq!(
        said,
        asks_for_the_base_only(
            &project,
            &read(&project).unwrap(),
            &description,
            &set.at("tree")
        )
        .unwrap_err()
    );
    nothing_ran(&set);

    // a tree that is none
    let (set, project, mut places) = whole("refused-tree", ASKS_THE_BASE, None);
    places.psibase = set.at("boost");
    assert!(refused(&set, &project, &places).contains("is not a psibase source tree"));
    nothing_ran(&set);
}

/// An app with no C++ part: nothing is asked and nothing is run, and no
/// place needs to be one. auth-any's project in the tree is a Rust
/// service.
#[test]
fn an_app_with_no_cpp_part_has_nothing_built_here() {
    let set = Set::new("whole-none");
    let project = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../packages/system/AuthAny");
    let nowhere = Places {
        toolchain: "/none".into(),
        psibase: "/none".into(),
        boost: "/none".into(),
        cache: set.at("cache"),
        archives: None,
        optimiser: Some("/none".into()),
    };
    let made = build(
        &project,
        &read(&project).unwrap_or_else(|fault| panic!("{fault}")),
        &set.at("built"),
        &nowhere,
        1,
        &mut |line| panic!("said: {line}"),
    )
    .unwrap();
    assert_eq!(made, []);
    assert!(!set.at("cache").exists());
    assert!(!set.at("built").exists());
}

// ---- a part that uses an outside library ------------------------------------------

/// The archive of a small library as a host makes it of a commit: a
/// header, two sources whose text says whose they are, and a file that
/// is no source of it.
fn archive_of(name: &str) -> Vec<u8> {
    let (a, b) = (format!("// a of {name}\n"), format!("// b of {name}\n"));
    packed::archive(&[
        OF_A_COMMIT,
        Entry::Folder("top-0123456/"),
        Entry::File("top-0123456/inc/lib.h", "// lib.h\n"),
        Entry::File("top-0123456/src/a.c", &a),
        Entry::File("top-0123456/src/b.cpp", &b),
        Entry::File("top-0123456/tools/t.c", "// t\n"),
    ])
}

/// A set as [`whole`] makes it, whose service uses outside libraries:
/// each a name, the handle its table names its archive by, and the bytes
/// that lie in the set's `archives` folder as that archive. The places
/// do not name that folder: the test does.
fn with_libraries(name: &str, libraries: &[(&str, &str, &[u8])]) -> (Set, PathBuf, Places) {
    let (set, project, places) = whole(name, ASKS_THE_BASE, None);
    let names: Vec<String> = libraries.iter().map(|l| format!("\"{}\"", l.0)).collect();
    let mut description = format!(
        "account = \"x\"\n[service]\nsource = \"src\"\nuses = [{}]\n",
        names.join(", ")
    );
    fs::create_dir_all(set.at("archives")).unwrap();
    for (library, handle, bytes) in libraries {
        description.push_str(&format!(
            "\n[lib.{library}]\nhandle = \"{handle}\"\n\
             locations = [\"https://example.invalid/them/{library}/archive/0123.tar.gz\"]\n\
             include = \"inc\"\ndefines = [\"A=1\"]\n"
        ));
        let file = set.at("archives").join(outside::file_name(library, handle));
        fs::write(file, bytes).unwrap();
    }
    set.write("project/app.toml", &description);
    (set, project, places)
}

/// A C++ SERVICE THAT USES AN OUTSIDE LIBRARY IS BUILT WHOLE: the
/// library's archive is taken from the folder that is named and unpacked
/// below what is built, each of its sources is compiled (a `.c` file by
/// `clang`), told its defines and given its own headers, the objects are
/// put into `lib<name>.a`, the part's source is given the library's
/// headers, and the link is given the library. Each command is said
/// before it is run. A file of the archive that is not under `src/` is
/// not compiled.
///
/// THE NEXT BUILD TAKES THE LIBRARY ANEW: a source that was changed in
/// the unpacked tree is not what is compiled, and the library holds this
/// build's objects and no others.
#[test]
fn a_cpp_service_with_an_outside_library_is_built_whole() {
    let bytes = archive_of("z");
    let handle = packed::handle(&bytes);
    let (set, project, mut places) = with_libraries("outside", &[("z", &handle, &bytes)]);
    places.archives = Some(set.at("archives"));
    let app = read(&project).unwrap_or_else(|fault| panic!("{fault}"));
    let built = set.at("built");
    let tree = built.join(format!("outside/z-{handle}"));
    let (at, toolchain) = (built.display(), set.at("toolchain"));
    let (lib, tools) = (tree.display(), toolchain.display());

    let mut said: Vec<String> = Vec::new();
    let made = build(&project, &app, &built, &places, 2, &mut |line| {
        said.push(line.to_string())
    })
    .unwrap_or_else(|said| panic!("{said}"));
    assert_eq!(
        made,
        [Made {
            role: Role::Service,
            module: built.join("service.not-optimised.wasm"),
            optimised: false
        }]
    );

    // what was said: the library taken, psibase's library made, and then
    // the part's five commands
    assert_eq!(
        said[0],
        format!(
            "[outside] z: {} unpacked into {lib}, 2 sources",
            set.at(&format!("archives/z-{handle}.tar.gz")).display()
        )
    );
    assert_eq!(said.len(), 1 + (1 + 5 + 7) + 1 + 5, "{said:#?}");
    let [a, b, library, compile, link] = &said[said.len() - 5..] else {
        panic!()
    };
    assert!(
        a.starts_with(&format!(
            "[service] z: src/a.c: {tools}/bin/clang --target="
        )),
        "{a}"
    );
    assert!(a.contains(&format!(" -DA=1 -I{lib}/inc ")), "{a}");
    assert!(
        a.ends_with(&format!(
            " -o {at}/objects/service/lib/z/src/a.c.o -c {lib}/src/a.c"
        )),
        "{a}"
    );
    assert!(
        b.starts_with(&format!(
            "[service] z: src/b.cpp: {tools}/bin/clang++ --target="
        )),
        "{b}"
    );
    assert_eq!(
        *library,
        format!(
            "[service] z: archive: {tools}/bin/llvm-ar rcs {at}/objects/service/libz.a \
             {at}/objects/service/lib/z/src/a.c.o {at}/objects/service/lib/z/src/b.cpp.o"
        )
    );
    assert!(compile.starts_with("[service] src/x.cpp: "), "{compile}");
    assert!(compile.contains(&format!(" -I{lib}/inc ")), "{compile}");
    assert!(
        link.contains(&format!(
            " -o {at}/service.not-optimised.wasm {at}/objects/service/libz.a "
        )),
        "{link}"
    );

    // what was run: the library's two sources and no other file of its
    // archive, each by its compiler, and then the part's own
    let compiled = set.compiled();
    assert_eq!(compiled.len(), 5 + 3, "{compiled:#?}");
    assert_eq!(
        compiled[5..],
        [
            format!("{lib}/src/a.c"),
            format!("{lib}/src/b.cpp"),
            project.join("src/x.cpp").display().to_string()
        ]
    );
    let of_this_build = "a.c.o by clang|// a of z|\nb.cpp.o by clang++|// b of z|\n";
    assert_eq!(set.read("built/objects/service/libz.a"), of_this_build);
    assert_eq!(
        set.read("built/service.not-optimised.wasm"),
        format!("linked:\nby clang++\n{ASKS_THE_BASE}")
    );

    // THE NEXT BUILD: the tree is unpacked anew
    fs::write(tree.join("src/a.c"), "// mine\n").unwrap();
    build(&project, &app, &built, &places, 2, &mut |_| ()).unwrap();
    assert_eq!(set.read("built/objects/service/libz.a"), of_this_build);
}

/// A BUILD THAT NEEDS AN ARCHIVE IT IS NOT GIVEN IS REFUSED BEFORE
/// ANYTHING IS UNPACKED OR RUN: where no folder of archives is named,
/// where the library's archive is not in it, and where the archive is of
/// other bytes than the description names (of two libraries the second's:
/// the first is not unpacked either). Each in the words of the check
/// itself; no compiler was run, and neither the cache nor the folder of
/// what is built was made.
#[test]
fn an_archive_that_is_not_given_stops_the_build_before_anything_runs() {
    let nothing_ran = |set: &Set| {
        assert_eq!(set.compiled(), [""; 0]);
        assert!(!set.at("cache").exists());
        assert!(!set.at("built").exists());
    };
    let refused = |set: &Set, project: &PathBuf, places: &Places| {
        let app = read(project).unwrap_or_else(|fault| panic!("{fault}"));
        build(project, &app, &set.at("built"), places, 2, &mut |line| {
            panic!("said: {line}")
        })
        .unwrap_err()
    };
    let bytes = archive_of("z");
    let handle = packed::handle(&bytes);
    let how = format!(
        "This build fetches nothing: put the archive's bytes into a folder, as the file \
         z-{handle}.tar.gz, and name that folder with --archives or in APP_BUILD_ARCHIVES. The \
         description says where they are to be had: \
         https://example.invalid/them/z/archive/0123.tar.gz"
    );

    // no folder is named (the archive lies in one: it is not looked for)
    let (set, project, mut places) = with_libraries("outside-unnamed", &[("z", &handle, &bytes)]);
    assert_eq!(places.archives, None);
    assert_eq!(
        refused(&set, &project, &places),
        format!("[lib.z] is an outside library, and no folder of archives is named. {how}")
    );
    nothing_ran(&set);

    // a folder is named, and the archive is not in it
    places.archives = Some(set.at("boost"));
    assert_eq!(
        refused(&set, &project, &places),
        format!(
            "[lib.z] is an outside library, and its archive is not in the folder that is \
             named: there is no {}. {how}",
            set.at(&format!("boost/z-{handle}.tar.gz")).display()
        )
    );
    nothing_ran(&set);

    // the archive of the second library is of other bytes
    let mut other = archive_of("z");
    other.push(0);
    let first = archive_of("y");
    let (set, project, mut places) = with_libraries(
        "outside-other-bytes",
        &[
            ("y", &packed::handle(&first), &first),
            ("z", &handle, &other),
        ],
    );
    places.archives = Some(set.at("archives"));
    assert_eq!(
        refused(&set, &project, &places),
        format!(
            "{} is not the archive [lib.z] names: its handle is {}, and the description says \
             {handle}. Nothing of it was unpacked",
            set.at(&format!("archives/z-{handle}.tar.gz")).display(),
            packed::handle(&other)
        )
    );
    nothing_ran(&set);

    // (with the bytes that are named, the two are taken and built)
    fs::write(set.at(&format!("archives/z-{handle}.tar.gz")), &bytes).unwrap();
    let app = read(&project).unwrap();
    build(&project, &app, &set.at("built"), &places, 2, &mut |_| ()).unwrap();
    assert_eq!(
        set.read("built/objects/service/liby.a"),
        "a.c.o by clang|// a of y|\nb.cpp.o by clang++|// b of y|\n"
    );
    assert!(set.at("built/objects/service/libz.a").is_file());
}
