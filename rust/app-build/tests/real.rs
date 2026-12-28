//! The real toolchain: what tests/cpp.rs and tests/library.rs read as
//! commands is run here, by the toolchain itself, on the real tree and
//! the smallest real C++ service.
//!
//! EVERY TEST HERE IS LEFT OUT OF A PLAIN `cargo test`, because it needs
//! what a machine may not have, and each place is named, never looked
//! for:
//!
//! ```text
//! WASI_SDK_PREFIX      the toolchain's folder (the one that holds bin/clang++)
//! APP_BUILD_BOOST      the folder of an unpacked Boost 1.81 that holds `boost`
//! APP_BUILD_WASM_OPT   Binaryen's wasm-opt (133 or newer), the program itself
//! APP_BUILD_JOBS       how many compilers may run at one time (unsaid: 1)
//! APP_BUILD_ARCHIVES   for verify-k1 alone: the folder that holds the archive
//!                      of libsecp256k1 its description names, as the file
//!                      `secp256k1-<handle>.tar.gz` (src/outside.rs)
//! ```
//!
//! The psibase source tree is the tree this crate is in, with PSIO in
//! external/psio at its pin. Run them with:
//!
//! ```text
//! cargo test --locked --offline --test real -- --ignored
//! ```
//!
//! A place that is not named, a PSIO that is not at its pin or a Boost of
//! another version fails the test with the sentence the build says. No
//! two of these tests run a compiler at one time. What they make, the
//! cache of the compiled library with it, is in a folder of their own
//! under the build's scratch folder and is removed when the test ends.

use app_build::cpp::{self, asks_for_the_base_only, commands, run, Does, Kit, Library};
use app_build::cpp_build::{self, Given, Made, Places};
use app_build::{kit, library, read, Role};
use psizam::admission::{admit_for_a_claim, Scope, VmOptions};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

/// One test at a time: a compiler is run.
static ONE_AT_A_TIME: Mutex<()> = Mutex::new(());

fn tree() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .canonicalize()
        .unwrap()
}

/// A folder made for one test, removed when the test ends.
struct Scratch(PathBuf);

impl Scratch {
    fn new(name: &str) -> Scratch {
        let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("real-{name}"));
        if dir.exists() {
            fs::remove_dir_all(&dir).unwrap();
        }
        fs::create_dir_all(&dir).unwrap();
        Scratch(dir)
    }
}

impl Drop for Scratch {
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

/// auth-any's service in C++ as a project of its own (tests/cpp.rs says
/// why it is made here): the description, and the real src/ and include/
/// of packages/system/AuthAny.
fn auth_any_in_cpp(scratch: &Scratch) -> PathBuf {
    let project = scratch.0.join("auth-any-cpp");
    fs::create_dir_all(&project).unwrap();
    fs::write(
        project.join("app.toml"),
        "account = \"auth-any\"\nname = \"auth-any-cpp\"\n\n[service]\nsource = \"src\"\n",
    )
    .unwrap();
    for folder in ["src", "include"] {
        copy_folder(
            &tree().join("packages/system/AuthAny").join(folder),
            &project.join(folder),
        );
    }
    project
}

/// A place that the one who runs these tests names.
fn named(variable: &str, what: &str) -> PathBuf {
    match std::env::var_os(variable) {
        Some(place) if !place.is_empty() => PathBuf::from(place),
        _ => panic!("this test runs the real compiler: name {what} in {variable}"),
    }
}

/// How many compilers may run at one time.
fn jobs() -> usize {
    match std::env::var("APP_BUILD_JOBS") {
        Ok(jobs) => jobs
            .parse()
            .unwrap_or_else(|_| panic!("APP_BUILD_JOBS is a number, not `{jobs}`")),
        Err(_) => 1,
    }
}

/// The names of what a module asks of a node (`module.name`) and of what
/// it gives, each list in the order of the names.
fn asks_and_gives(module: &[u8]) -> (Vec<String>, Vec<String>) {
    fn number(bytes: &[u8], at: &mut usize) -> usize {
        let (mut value, mut shift) = (0usize, 0);
        loop {
            let byte = bytes[*at];
            *at += 1;
            value |= ((byte & 0x7f) as usize) << shift;
            shift += 7;
            if byte < 0x80 {
                return value;
            }
        }
    }
    fn name(bytes: &[u8], at: &mut usize) -> String {
        let length = number(bytes, at);
        *at += length;
        String::from_utf8(bytes[*at - length..*at].to_vec()).unwrap()
    }
    let (mut asks, mut gives) = (Vec::new(), Vec::new());
    let mut at = 8;
    while at < module.len() {
        let section = module[at];
        at += 1;
        let size = number(module, &mut at);
        let end = at + size;
        // 2: what is imported; 7: what is exported
        if section == 2 || section == 7 {
            for _ in 0..number(module, &mut at) {
                if section == 2 {
                    let from = name(module, &mut at);
                    asks.push(format!("{from}.{}", name(module, &mut at)));
                    // (a function: the one kind of thing a service asks for)
                    assert_eq!(module[at], 0);
                } else {
                    gives.push(name(module, &mut at));
                }
                at += 1;
                number(module, &mut at);
            }
        }
        at = end;
    }
    asks.sort();
    gives.sort();
    (asks, gives)
}

/// THE SMALLEST REAL C++ SERVICE IS REALLY COMPILED, by the command that
/// tests/cpp.rs reads and this machine's toolchain: auth-any's one
/// source, to one object, with the flags as they are held to the tree's
/// CMake files and the header folders the tree's kit names.
#[test]
#[ignore = "runs the real compiler: name WASI_SDK_PREFIX and APP_BUILD_BOOST, pass --ignored"]
fn auth_any_in_cpp_is_really_compiled() {
    let _one = ONE_AT_A_TIME
        .lock()
        .unwrap_or_else(|held| held.into_inner());
    let psibase = tree();
    let toolchain = cpp::toolchain(None, std::env::var_os(cpp::TOOLCHAIN_VARIABLE).as_deref())
        .unwrap_or_else(|said| panic!("{said}"));
    let boost = named("APP_BUILD_BOOST", "the folder of an unpacked Boost 1.81");

    let kit = kit::read(&psibase).unwrap_or_else(|said| panic!("{said}"));
    kit::psio_is_at_its_pin(&psibase, &kit).unwrap_or_else(|said| panic!("{said}"));
    kit::boost_is(&boost, &kit).unwrap_or_else(|said| panic!("{said}"));

    let scratch = Scratch::new("compile");
    let project = auth_any_in_cpp(&scratch);
    let app = read(&project).unwrap_or_else(|fault| panic!("{fault}"));
    asks_for_the_base_only(&project, &app, &kit, &psibase).unwrap_or_else(|said| panic!("{said}"));

    let built = scratch.0.join("built");
    let with = Kit {
        toolchain,
        library: Library {
            headers: kit.header_folders(&psibase, &boost),
            // (the link is not run here)
            compiled: scratch.0.join("no-library"),
            made_by: "nothing: there is none".into(),
        },
        optimiser: None,
        outside: Vec::new(),
    };
    let all = commands(&project, &app, &built, &with).unwrap();
    assert_eq!(all.len(), 2);
    let compile = &all[0];
    assert_eq!(
        compile.does,
        Does::Compile {
            source: "src/AuthAny.cpp".to_string()
        }
    );

    let said = run(compile).unwrap_or_else(|said| panic!("{said}"));
    // not a word from the compiler: no warning
    assert_eq!(said, "");
    // one object, and it is a WebAssembly object
    let object = built.join("objects/service/src/AuthAny.cpp.o");
    assert_eq!(compile.makes, object);
    let bytes = fs::read(&object).unwrap();
    assert_eq!(bytes[..8], *b"\0asm\x01\0\0\0");
    // (a linked module has no such section; an object that is to be
    // linked does)
    let text = String::from_utf8_lossy(&bytes);
    assert!(text.contains("linking") && text.contains("reloc.CODE"));
    println!("{compile}\n{}  {} bytes", object.display(), bytes.len());
}

/// THE LIBRARY IS REALLY COMPILED, AND AUTH-ANY IS REALLY LINKED WITH IT:
/// every source the tree's kit names, by this machine's toolchain, into
/// a cache this test makes; the two changed copies of the toolchain's
/// libraries; then the service's own compile and its link.
///
/// The module asks a node for what the tree's own build of auth-any asks
/// for and gives what that gives, by name. The linker's map says which
/// allocator and which abort message it holds: psibase's, out of the two
/// changed libraries, and nothing of the toolchain's that they replace.
#[test]
#[ignore = "runs the real compiler: name WASI_SDK_PREFIX and APP_BUILD_BOOST, pass --ignored"]
fn auth_any_in_cpp_is_linked_with_the_library_this_build_compiled() {
    let _one = ONE_AT_A_TIME
        .lock()
        .unwrap_or_else(|held| held.into_inner());
    let psibase = tree();
    let toolchain = cpp::toolchain(None, std::env::var_os(cpp::TOOLCHAIN_VARIABLE).as_deref())
        .unwrap_or_else(|said| panic!("{said}"));
    let boost = named("APP_BUILD_BOOST", "the folder of an unpacked Boost 1.81");

    let kit = kit::read(&psibase).unwrap_or_else(|said| panic!("{said}"));
    kit::psio_is_at_its_pin(&psibase, &kit).unwrap_or_else(|said| panic!("{said}"));
    kit::boost_is(&boost, &kit).unwrap_or_else(|said| panic!("{said}"));

    let scratch = Scratch::new("link");
    let project = auth_any_in_cpp(&scratch);
    let app = read(&project).unwrap_or_else(|fault| panic!("{fault}"));

    // the library, into this test's own cache
    let cache = scratch.0.join("cache");
    let version = library::version_of(&toolchain).unwrap_or_else(|said| panic!("{said}"));
    let planned = || {
        library::plan(&psibase, &kit, &boost, &toolchain, &version, &cache)
            .unwrap_or_else(|said| panic!("{said}"))
    };
    let plan = planned();
    assert_eq!(plan.objects.len(), 49);
    let began = std::time::Instant::now();
    let done = library::make(&plan, jobs(), &mut |_| ()).unwrap_or_else(|said| panic!("{said}"));
    assert_eq!(
        (done.compiled.len(), done.kept, done.archived),
        (49, 0, true)
    );
    println!(
        "the library: 49 sources compiled and 6 libraries made in {} s, at most {} at a time",
        began.elapsed().as_secs(),
        jobs()
    );
    // asked for again: all of it is in the cache, and no program is run
    let again = library::make(&planned(), jobs(), &mut |line| panic!("run again: {line}"))
        .unwrap_or_else(|said| panic!("{said}"));
    assert_eq!(
        (again.compiled.len(), again.kept, again.archived),
        (0, 49, false)
    );

    // the service: its compile, and its link with that library
    let built = scratch.0.join("built");
    let with = Kit {
        toolchain,
        library: Library {
            headers: kit.header_folders(&psibase, &boost),
            compiled: plan.folder.clone(),
            made_by: plan.made_by(),
        },
        // (stopped after the link: the whole build is the next test)
        optimiser: None,
        outside: Vec::new(),
    };
    let all = commands(&project, &app, &built, &with).unwrap();
    for command in &all {
        let said = run(command).unwrap_or_else(|said| panic!("{said}"));
        assert_eq!(said, "", "{command}");
    }
    let link = &all[1];
    assert_eq!(link.does, Does::Link);
    let module = built.join("service.not-optimised.wasm");
    assert_eq!(link.makes, module);
    let bytes = fs::read(&module).unwrap();
    assert_eq!(bytes[..8], *b"\0asm\x01\0\0\0");

    let (asks, gives) = asks_and_gives(&bytes);
    assert_eq!(asks, ["env.abortMessage", "env.kvClose", "env.setRetval"]);
    assert_eq!(gives, ["called", "memory", "psibase_alloc", "start"]);

    let map = fs::read_to_string(built.join("objects/service/link.map")).unwrap();
    for member in [
        "libpsibase-service-base.a(Service.cpp.o)",
        "libpsibase.a(codecAbort.cpp.o)",
        "libc-simple-malloc.a(simple_malloc.cpp.o)",
        "libc++abi-replacements.a(abort_message.cpp.o)",
    ] {
        assert!(
            map.contains(&format!("{}/{member}", plan.folder.display())),
            "the map names no {member}"
        );
    }
    assert!(!map.contains("dlmalloc"));
    println!("{link}\n{}  {} bytes", module.display(), bytes.len());
}

/// THE WHOLE BUILD, BY THE REAL THREE PROGRAMS, from places that are each
/// named: the library into a cache this test makes, auth-any's compile
/// and link, and Binaryen's wasm-opt on what the link left. The module
/// asks a node for the same and gives the same as before it was
/// optimised, is smaller, and still says which instructions it holds.
///
/// Then the plain choice to stop after the link, with the same cache:
/// nothing of the library is compiled again, the module of the build
/// before does not stay, and what is left is said to be not optimised.
#[test]
#[ignore = "runs the real compiler and wasm-opt: name them (see the top), pass --ignored"]
fn auth_any_in_cpp_is_built_whole() {
    let _one = ONE_AT_A_TIME
        .lock()
        .unwrap_or_else(|held| held.into_inner());
    let scratch = Scratch::new("whole");
    let project = auth_any_in_cpp(&scratch);
    let app = read(&project).unwrap_or_else(|fault| panic!("{fault}"));
    let built = scratch.0.join("built");

    // the tree is this one and the cache this test's; the rest is named
    // by the variables, and a place that is not named is the fault
    let given = Given {
        psibase: Some(tree().into()),
        cache: Some(scratch.0.join("cache").into()),
        ..Given::default()
    };
    let places =
        cpp_build::places(&given, &cpp_build::environment).unwrap_or_else(|said| panic!("{said}"));

    let mut said: Vec<String> = Vec::new();
    let made = cpp_build::build(&project, &app, &built, &places, jobs(), &mut |line| {
        said.push(line.to_string())
    })
    .unwrap_or_else(|said| panic!("{said}"));
    let module = built.join("service.wasm");
    assert_eq!(
        made,
        [Made {
            role: Role::Service,
            module: module.clone(),
            optimised: true
        }]
    );
    // 49 compiles of the library, 7 commands for its libraries and the
    // line that sums it up, then the part's three
    assert_eq!(said.len(), 49 + 2 + 4 + 2 * 4 + 1 + 3, "{said:#?}");
    let optimise = said.last().unwrap();
    assert!(optimise.starts_with("[service] optimise: "), "{optimise}");

    let linked = fs::read(built.join("service.not-optimised.wasm")).unwrap();
    let bytes = fs::read(&module).unwrap();
    assert_eq!(bytes[..8], *b"\0asm\x01\0\0\0");
    assert!(bytes.len() < linked.len());
    assert_eq!(asks_and_gives(&bytes), asks_and_gives(&linked));
    assert_eq!(
        asks_and_gives(&bytes).0,
        ["env.abortMessage", "env.kvClose", "env.setRetval"]
    );
    for module in [&linked, &bytes] {
        assert!(String::from_utf8_lossy(module).contains("target_features"));
    }
    println!(
        "{}\n{optimise}\n{}  {} bytes (linked: {} bytes)",
        said[said.len() - 4],
        made[0],
        bytes.len(),
        linked.len()
    );

    // THE PLAIN CHOICE to stop after the link
    let places = Places {
        optimiser: None,
        ..places
    };
    let mut said: Vec<String> = Vec::new();
    let made = cpp_build::build(&project, &app, &built, &places, jobs(), &mut |line| {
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
    assert!(made[0]
        .to_string()
        .ends_with("NOT OPTIMISED: not what a deploy takes"));
    assert!(!module.exists());
    // the library was kept: its line, the compile and the link
    assert_eq!(said.len(), 3, "{said:#?}");
    assert!(said[0].ends_with(": 0 of 49 sources compiled now, the others kept"));
    println!("{}", made[0]);
}

/// VERIFY-K1 IN C++, BUILT FROM ITS OWN FOLDER, IS CODE A CLAIM MAY NAME:
/// the node's own rule for such code admits the module, so it holds no
/// float (no f32 or f64 as a type anywhere, and no operator of floats),
/// no vector and no atomic operator, and asks a node for nothing a chain's
/// service may not ask for. And it asks for exactly two functions:
/// `setRetval` for its answer and `abortMessage` for a refusal.
///
/// What this holds out: libsecp256k1's own default callbacks print with
/// `fprintf`, and a module that links them links the C library's printing,
/// which holds `f64`: the node then refuses the module before a check
/// runs, in the words `the type f64: a claim's code may hold none`. The
/// description tells the library to take its callbacks from the service
/// (`USE_EXTERNAL_DEFAULT_CALLBACKS=1`), and the service gives them
/// (`psibase/secp256k1Callbacks.hpp`).
#[test]
#[ignore = "runs the real compiler and wasm-opt: name them and APP_BUILD_ARCHIVES (see the top), pass --ignored"]
fn verify_k1_in_cpp_is_code_a_claim_may_name() {
    let _one = ONE_AT_A_TIME
        .lock()
        .unwrap_or_else(|held| held.into_inner());
    let scratch = Scratch::new("verify-k1");
    let project = tree().join("packages/system/VerifyK1");
    let app = read(&project).unwrap_or_else(|fault| panic!("{fault}"));
    let built = scratch.0.join("built");
    let given = Given {
        psibase: Some(tree().into()),
        cache: Some(scratch.0.join("cache").into()),
        ..Given::default()
    };
    let places =
        cpp_build::places(&given, &cpp_build::environment).unwrap_or_else(|said| panic!("{said}"));
    let made = cpp_build::build(&project, &app, &built, &places, jobs(), &mut |_| ())
        .unwrap_or_else(|said| panic!("{said}"));
    let module = built.join("service.wasm");
    assert_eq!(
        made,
        [Made {
            role: Role::Service,
            module: module.clone(),
            optimised: true
        }]
    );
    let bytes = fs::read(&module).unwrap();

    // the node's rule for a claim's code, as a chain applies it to a
    // service (psizam's admission, which the node runs before it compiles)
    if let Err(refusal) = admit_for_a_claim(&bytes, &VmOptions::default(), 0, Scope::Chain) {
        panic!("verify-k1 in C++ is not code a claim may name: {refusal}");
    }
    let (asks, gives) = asks_and_gives(&bytes);
    assert_eq!(asks, ["env.abortMessage", "env.setRetval"]);
    assert_eq!(gives, ["called", "memory", "psibase_alloc", "start"]);
    println!("{}  {} bytes", made[0], bytes.len());
}
