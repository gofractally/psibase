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
mod script;

use app_build::cpp::{self, asks_for_the_base_only};
use app_build::cpp_build::{build, places, Given, Made, Places};
use app_build::{kit, read, Role};
use fake::Set;
use std::ffi::OsString;
use std::path::{Path, PathBuf};

// ---- every place is named ---------------------------------------------------------

/// Every variable names its place.
fn all_named(name: &str) -> Option<OsString> {
    match name {
        "WASI_SDK_PREFIX" => Some("/v/toolchain".into()),
        "APP_BUILD_PSIBASE" => Some("/v/psibase".into()),
        "APP_BUILD_BOOST" => Some("/v/boost".into()),
        "APP_BUILD_CACHE" => Some("/v/cache".into()),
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
        optimiser: Some("/o/wasm-opt".into()),
    };
    assert_eq!(places(&given, &all_named).unwrap(), named);
    assert_eq!(places(&given, &|_| None).unwrap(), named);
    assert_eq!(Given::from_words(&[]).unwrap(), Given::default());
}

/// A PLACE THAT IS NAMED NOWHERE STOPS THE BUILD, in words that say how
/// to name it. Nothing is looked for in its place, and no folder is
/// chosen for the one who builds: not for the cache either.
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
         --cache, --wasm-opt, --not-optimised, --jobs"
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
