//! The real toolchain: what tests/cpp.rs reads as commands is run here,
//! by the compiler itself, on the smallest real C++ service.
//!
//! EVERY TEST HERE IS LEFT OUT OF A PLAIN `cargo test`, because it needs
//! what a machine may not have, and each place is named, never looked
//! for:
//!
//! ```text
//! WASI_SDK_PREFIX   the toolchain's folder (the one that holds bin/clang++)
//! APP_BUILD_BOOST   the folder of an unpacked Boost 1.81 that holds `boost`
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
//! two of these tests run a compiler at one time. What they make is in a
//! folder of their own under the build's scratch folder and is removed
//! when the test ends.

use app_build::cpp::{self, asks_for_the_base_only, commands, run, Does, Kit, Library};
use app_build::{kit, read};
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
            // (the link is not run here: the library is not compiled yet)
            compiled: scratch.0.join("no-library-yet"),
            scripts: scratch.0.join("no-scripts"),
        },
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
