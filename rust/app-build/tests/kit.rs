//! The kit: what psibase's tree gives the build of a C++ service
//! (libraries/psibase/kit.toml), held to the tree's own CMake lists; and
//! the two things of it that are not the tree's own files, PSIO at its
//! pin and Boost at its version.
//!
//! No compiler is run here. A tree, a PSIO or a Boost that is not the
//! real one is written into a folder of its own under the build's
//! scratch folder and removed when its test ends.

use app_build::cpp::{self, Linked};
use app_build::kit::{self, Changes, Description, Made, Psio};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

fn tree() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn text_of(file: &str) -> String {
    fs::read_to_string(tree().join(file)).unwrap_or_else(|e| panic!("{file}: {e}"))
}

/// Each line that names something in the block that `begins` opens, up to
/// its closing bracket, without `${suffix}`.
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

fn under(folder: &str, names: Vec<String>) -> Vec<String> {
    names
        .into_iter()
        .map(|name| format!("{folder}/{name}"))
        .collect()
}

fn library<'a>(kit: &'a Description, name: &str) -> &'a Made {
    kit.libraries
        .iter()
        .find(|made| made.name == name)
        .unwrap_or_else(|| panic!("the kit has no library `{name}`"))
}

// ---- the tree's own kit ---------------------------------------------------

/// THE KIT IS A COPY OF THE TREE'S CMAKE LISTS, and is held to them here:
/// a folder or a source that is added there, or taken out, is seen.
#[test]
fn the_kit_is_held_to_the_trees_cmake_lists() {
    let kit = kit::read(&tree()).unwrap();
    let psibase = text_of("libraries/psibase/CMakeLists.txt");

    // psibase's own headers
    assert!(psibase.contains(
        "target_mapped_include_directories(psibase${suffix} PUBLIC common/include wasm32-psibase)"
    ));
    assert_eq!(
        kit.headers,
        [
            "libraries/psibase/common/include",
            "libraries/psibase/wasm32-psibase"
        ]
    );

    // the base services' interfaces: the two lists a system service is
    // built with
    let system = text_of("packages/system/CMakeLists.txt");
    assert!(system.contains(
        "target_link_libraries(${name}${suffix} PUBLIC services_system${suffix} services_local \
         psibase-service-simple-malloc${suffix})"
    ));
    let mut services = under(
        "packages/system",
        block(
            &system,
            "target_mapped_include_directories(services_system${suffix} INTERFACE",
        ),
    );
    services.extend(under(
        "packages/local",
        block(
            &text_of("packages/local/CMakeLists.txt"),
            "target_mapped_include_directories(services_local INTERFACE",
        ),
    ));
    assert_eq!(kit.services, services);
    assert_eq!(kit.services.len(), 33);

    // PSIO: where, at which commit, and its header folders
    let pins = text_of("cmake/PsibaseDependencies.cmake");
    let psio = block(&pins, "FetchContent_Declare(psio");
    assert!(psio.contains(&format!("GIT_TAG {}", kit.psio.commit)));
    assert!(psio.contains(&format!(
        "SOURCE_DIR \"${{psibase_root}}/{}\"",
        kit.psio.folder
    )));
    let libraries = text_of("libraries/CMakeLists.txt");
    assert!(libraries.contains(&format!(
        "set(PSIBASE_PSIO_SOURCE_DIR \"${{ROOT_SOURCE_DIR}}/{}\")",
        kit.psio.folder
    )));
    assert!(libraries.contains("set(psio_cpp \"${PSIBASE_PSIO_SOURCE_DIR}/cpp\")"));
    assert!(libraries.contains(
        "target_include_directories(psio INTERFACE\n        \"${psio_cpp}/include\" \
         \"${psio_cpp}/external/xxhash\")"
    ));
    assert_eq!(kit.psio.headers, ["cpp/include", "cpp/external/xxhash"]);

    // Boost
    assert_eq!(kit.boost, "1.81");
    assert!(text_of("wasm/boost/CMakeLists.txt")
        .contains("set(BOOST_EXTRACTED ${BOOST_DIR}/boost_1_81_0)"));

    // the libraries: exactly the ones a service is linked with
    let names: Vec<&str> = kit
        .libraries
        .iter()
        .map(|made| made.name.as_str())
        .collect();
    let mut linked: Vec<&str> = cpp::LINKED
        .iter()
        .filter_map(|linked| match linked {
            Linked::Library(name) => Some(*name),
            Linked::Toolchain(_) => None,
        })
        .collect();
    linked.sort();
    let mut sorted = names.clone();
    sorted.sort();
    assert_eq!(sorted, linked);

    // psibase: the tree's sources, in its order, but for the ones that
    // need the compiled code of an outside library
    let made = library(&kit, "psibase");
    let mut all = under(
        "libraries/psibase",
        block(&psibase, "target_sources(psibase${suffix} PRIVATE"),
    );
    assert!(psibase.contains("target_sources(psibase${suffix} PRIVATE common/src/codecAbort.cpp)"));
    all.push("libraries/psibase/common/src/codecAbort.cpp".to_string());
    assert_eq!(all.len(), 27);
    let kept: Vec<String> = all
        .iter()
        .filter(|source| !made.left_out.contains(source))
        .cloned()
        .collect();
    assert_eq!(made.sources, kept);
    assert_eq!(made.sources.len() + made.left_out.len(), all.len());
    assert!(made.headers && made.defines.is_empty() && made.changes.is_none());
    // (what is left out is what asks for OpenSSL or zlib, and nothing else is)
    let outside = |source: &String| {
        let text = text_of(source);
        text.contains("#include <openssl/") || text.contains("#include <zlib.h>")
    };
    assert!(made.left_out.iter().all(outside));
    assert_eq!(made.left_out.len(), 5);
    assert!(!made.sources.iter().any(outside));
    assert!(psibase.contains(
        "target_link_libraries(psibase${suffix} PUBLIC psio::psio rapidjson boost \
         OpenSSL::Crypto ZLIB::ZLIB "
    ));

    // psibase-service-base: its sources are told that they are a service's
    let made = library(&kit, "psibase-service-base");
    assert_eq!(
        made.sources,
        under(
            "libraries/psibase",
            block(
                &psibase,
                "target_sources(psibase-service-base${suffix} PRIVATE"
            )
        )
    );
    assert_eq!(made.defines, [cpp::SERVICE.strip_prefix("-D").unwrap()]);
    assert!(made.headers && made.left_out.is_empty() && made.changes.is_none());

    // the two that are compiled with nothing but the compiler's own headers
    let bare = |made: &Made| !made.headers && made.defines.is_empty() && made.left_out.is_empty();
    let made = library(&kit, "psibase-service-verbose-abort");
    assert!(psibase.contains(
        "add_library(psibase-service-verbose-abort${suffix} service/src/verbose_abort_message.cpp)"
    ));
    assert_eq!(
        made.sources,
        ["libraries/psibase/service/src/verbose_abort_message.cpp"]
    );
    assert!(bare(made) && made.changes.is_none());
    let made = library(&kit, "psibase-service-wasi-polyfill");
    assert_eq!(
        made.sources,
        under(
            "libraries/psibase",
            block(
                &psibase,
                "target_sources(psibase-service-wasi-polyfill${suffix} PRIVATE"
            )
        )
    );
    assert_eq!(made.sources.len(), 19);
    assert!(bare(made) && made.changes.is_none());

    // the two changed copies of a library of the toolchain: which library,
    // which member leaves it, which source takes its place
    for (name, objects, source, library, without) in [
        (
            "c-simple-malloc",
            "simple-malloc-objects",
            "service/src/simple_malloc.cpp",
            "libc.a",
            "dlmalloc.o",
        ),
        (
            "c++abi-replacements",
            "c++abi-objects",
            "service/src/abort_message.cpp",
            "libc++abi.a",
            "abort_message.cpp.o",
        ),
    ] {
        let made = self::library(&kit, name);
        assert!(psibase.contains(&format!(
            "add_library({objects}${{suffix}} OBJECT {source})"
        )));
        assert!(psibase.contains(&format!(
            "COMMAND cp ${{WASI_SDK_PREFIX}}/share/wasi-sysroot/lib/{}/{library} \
             lib{name}${{suffix}}.a",
            cpp::TARGET
        )));
        assert!(psibase.contains(&format!(
            "COMMAND ${{WASI_SDK_PREFIX}}/bin/llvm-ar d lib{name}${{suffix}}.a {without}"
        )));
        assert_eq!(made.sources, [format!("libraries/psibase/{source}")]);
        assert_eq!(
            made.changes,
            Some(Changes {
                library: library.to_string(),
                without: without.to_string()
            })
        );
        assert!(bare(made));
    }

    // 49 sources in all, of the tree's 54
    let sources: usize = kit.libraries.iter().map(|made| made.sources.len()).sum();
    assert_eq!(sources, 49);

    // the folders a source is compiled with, in the tree's order
    let folders = kit.header_folders(Path::new("/tree"), Path::new("/boost"));
    assert_eq!(folders.len(), 33 + 2 + 2 + 1);
    assert_eq!(
        folders[0],
        Path::new("/tree/packages/system/Accounts/include")
    );
    assert_eq!(
        folders[33..],
        [
            "/tree/libraries/psibase/common/include",
            "/tree/libraries/psibase/wasm32-psibase",
            "/tree/external/psio/cpp/include",
            "/tree/external/psio/cpp/external/xxhash",
            "/boost"
        ]
        .map(PathBuf::from)
    );
}

// ---- a kit that is not right ----------------------------------------------

/// A folder made for one test, removed when the test ends.
struct Scratch(PathBuf);

impl Scratch {
    fn new(name: &str, files: &[(&str, &str)]) -> Scratch {
        let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("kit-{name}"));
        if dir.exists() {
            fs::remove_dir_all(&dir).unwrap();
        }
        fs::create_dir_all(&dir).unwrap();
        let scratch = Scratch(dir);
        for (path, text) in files {
            scratch.write(path, text);
        }
        scratch
    }

    fn write(&self, path: &str, text: &str) {
        let path = self.0.join(path);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, text).unwrap();
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

/// A small kit that is right: one library of two sources, one changed
/// copy.
const SMALL: &str = "\
headers = [\"lib/include\"]
services = [\"services/one/include\"]

[psio]
folder = \"psio\"
commit = \"0123456789abcdef0123456789abcdef01234567\"
headers = [\"include\"]

[boost]
version = \"1.81\"

[[library]]
name = \"one\"
headers = true
defines = [\"TOLD\"]
sources = [\"lib/src/a.cpp\", \"lib/src/b.c\"]

[[library]]
name = \"c-changed\"
changes = \"libc.a\"
without = \"dlmalloc.o\"
sources = [\"lib/src/m.cpp\"]
";

fn small_tree(name: &str, description: &str) -> Scratch {
    Scratch::new(
        name,
        &[
            (kit::DESCRIPTION, description),
            ("lib/include/one.hpp", ""),
            ("services/one/include/One.hpp", ""),
            ("lib/src/a.cpp", ""),
            ("lib/src/b.c", ""),
            ("lib/src/m.cpp", ""),
        ],
    )
}

/// A kit is read as it is written.
#[test]
fn a_small_kit_is_read_as_written() {
    let tree = small_tree("small", SMALL);
    assert_eq!(
        kit::read(&tree.0).unwrap(),
        Description {
            headers: vec!["lib/include".to_string()],
            services: vec!["services/one/include".to_string()],
            psio: Psio {
                folder: "psio".to_string(),
                commit: "0123456789abcdef0123456789abcdef01234567".to_string(),
                headers: vec!["include".to_string()],
            },
            boost: "1.81".to_string(),
            libraries: vec![
                Made {
                    name: "one".to_string(),
                    headers: true,
                    defines: vec!["TOLD".to_string()],
                    sources: vec!["lib/src/a.cpp".to_string(), "lib/src/b.c".to_string()],
                    left_out: vec![],
                    changes: None,
                },
                Made {
                    name: "c-changed".to_string(),
                    headers: false,
                    defines: vec![],
                    sources: vec!["lib/src/m.cpp".to_string()],
                    left_out: vec![],
                    changes: Some(Changes {
                        library: "libc.a".to_string(),
                        without: "dlmalloc.o".to_string(),
                    }),
                },
            ],
        }
    );
}

/// A tree with no kit is not one this build can use, and a kit that
/// names what is not there, or says what a kit does not say, is refused
/// with its line: nothing is passed over.
#[test]
fn a_kit_that_is_not_right_is_refused() {
    let none = Scratch::new("none", &[("README", "")]);
    let said = kit::read(&none.0).unwrap_err();
    assert!(
        said.starts_with(&format!(
            "{} is not a psibase source tree this build can use: it has no \
             libraries/psibase/kit.toml, which says what the tree gives the build of a C++ \
             service (",
            none.0.display()
        )),
        "{said}"
    );

    for (case, (from, to, said)) in [
        (
            "\"lib/src/a.cpp\", ",
            "\"lib/src/gone.cpp\", ",
            "libraries/psibase/kit.toml line 16: sources names the file `lib/src/gone.cpp`, \
             which is not in the tree",
        ),
        (
            "headers = [\"lib/include\"]",
            "headers = [\"lib/../../include\"]",
            "libraries/psibase/kit.toml line 1: headers names `lib/../../include`, which is \
             not a path from the root of the tree",
        ),
        (
            "services = [\"services/one/include\"]",
            "services = [\"services/two/include\"]",
            "libraries/psibase/kit.toml line 2: services names the folder \
             `services/two/include`, which is not in the tree",
        ),
        (
            "defines = [\"TOLD\"]",
            "flags = [\"-O0\"]",
            "libraries/psibase/kit.toml line 15: a library has no key `flags`. Its keys: name, \
             headers, defines, sources, left-out, changes, without",
        ),
        (
            "without = \"dlmalloc.o\"\n",
            "",
            "libraries/psibase/kit.toml line 18: the library `c-changed` says one of `changes` \
             and `without`: a changed copy of a library of the toolchain says both, which \
             library and which member is taken out",
        ),
        (
            "commit = \"0123456789abcdef0123456789abcdef01234567\"",
            "commit = \"main\"",
            "libraries/psibase/kit.toml line 6: [psio] commit is the whole name of a commit: \
             forty digits, 0 to f",
        ),
        (
            "[boost]\nversion = \"1.81\"\n",
            "",
            "libraries/psibase/kit.toml: it does not say `[boost]`",
        ),
        (
            "name = \"c-changed\"",
            "name = \"one\"",
            "libraries/psibase/kit.toml line 18: the library `one` is written twice",
        ),
    ]
    .into_iter()
    .enumerate()
    {
        assert!(
            SMALL.contains(from),
            "case {case}: {from:?} is not in SMALL"
        );
        let tree = small_tree(&format!("wrong-{case}"), &SMALL.replace(from, to));
        assert_eq!(kit::read(&tree.0).unwrap_err(), said, "case {case}");
    }
}

// ---- PSIO at its pin --------------------------------------------------------

fn git(folder: &Path, args: &[&str]) -> String {
    let said = Command::new("git")
        .arg("-C")
        .arg(folder)
        .args([
            "-c",
            "user.name=test",
            "-c",
            "user.email=test@example.invalid",
            "-c",
            "commit.gpgsign=false",
        ])
        .args(args)
        .output()
        .unwrap();
    assert!(
        said.status.success(),
        "git {args:?}: {}",
        String::from_utf8_lossy(&said.stderr)
    );
    String::from_utf8_lossy(&said.stdout).trim().to_string()
}

/// A tree whose PSIO is a repository with two commits; the kit pins the
/// one that is checked out. The tree, and the name of the other commit.
fn tree_with_psio(name: &str) -> (Scratch, String) {
    let tree = small_tree(name, SMALL);
    tree.write("psio/include/psio/a.hpp", "// one\n");
    let psio = tree.0.join("psio");
    git(&psio, &["init", "--quiet"]);
    git(&psio, &["add", "."]);
    git(&psio, &["commit", "--quiet", "-m", "one"]);
    let first = git(&psio, &["rev-parse", "HEAD"]);
    tree.write("psio/include/psio/a.hpp", "// two\n");
    git(&psio, &["commit", "--quiet", "-a", "-m", "two"]);
    let pin = git(&psio, &["rev-parse", "HEAD"]);
    tree.write(
        kit::DESCRIPTION,
        &SMALL.replace("0123456789abcdef0123456789abcdef01234567", &pin),
    );
    (tree, first)
}

/// PSIO IS AT THE COMMIT THE TREE PINS, WITH NOTHING CHANGED, OR THE
/// BUILD STOPS and names the pin. Nothing is fetched and nothing is
/// checked out.
#[test]
fn psio_is_at_its_pin_or_the_build_stops() {
    let (tree, first) = tree_with_psio("psio");
    let kit = kit::read(&tree.0).unwrap();
    let pin = kit.psio.commit.clone();
    let psio = tree.0.join("psio");
    assert_eq!(kit::psio_is_at_its_pin(&tree.0, &kit), Ok(()));

    let stop = |what: String| {
        format!(
            "PSIO is not at its pin: {what}. psibase pins the commit {pin} of PSIO, in psio \
             (libraries/psibase/kit.toml). Check that commit out there; this build fetches \
             nothing"
        )
    };

    // a file of it changed
    tree.write("psio/include/psio/a.hpp", "// mine\n");
    assert_eq!(
        kit::psio_is_at_its_pin(&tree.0, &kit).unwrap_err(),
        stop(format!(
            "{} is at that commit with files changed (the first: M include/psio/a.hpp)",
            psio.display()
        ))
    );
    tree.write("psio/include/psio/a.hpp", "// two\n");
    assert_eq!(kit::psio_is_at_its_pin(&tree.0, &kit), Ok(()));

    // at another commit
    git(&psio, &["checkout", "--quiet", &first]);
    assert_eq!(
        kit::psio_is_at_its_pin(&tree.0, &kit).unwrap_err(),
        stop(format!("{} is at {first}", psio.display()))
    );
    // (it was not moved: asking changes nothing)
    assert_eq!(git(&psio, &["rev-parse", "HEAD"]), first);

    // not there at all
    fs::remove_dir_all(&psio).unwrap();
    assert_eq!(
        kit::psio_is_at_its_pin(&tree.0, &kit).unwrap_err(),
        stop(format!("{} is not there", psio.display()))
    );
}

// ---- Boost at its version -----------------------------------------------------

/// Boost's folder is given, and its own file says which Boost it is: the
/// kit's, or the build stops.
#[test]
fn boost_is_the_version_the_kit_says() {
    let tree = small_tree("boost-kit", SMALL);
    let kit = kit::read(&tree.0).unwrap();
    let version = |lib: &str| {
        format!(
            "#ifndef BOOST_VERSION_HPP\n#define BOOST_VERSION 108100\n\
             #define BOOST_LIB_VERSION \"{lib}\"\n#endif\n"
        )
    };

    let right = Scratch::new("boost-right", &[("boost/version.hpp", &version("1_81"))]);
    assert_eq!(kit::boost_is(&right.0, &kit), Ok(()));

    let other = Scratch::new("boost-other", &[("boost/version.hpp", &version("1_84"))]);
    assert_eq!(
        kit::boost_is(&other.0, &kit).unwrap_err(),
        format!(
            "{} holds Boost 1.84, and psibase is built with Boost 1.81 \
             (libraries/psibase/kit.toml). Name the folder of that one",
            other.0.display()
        )
    );

    // the folder above the headers, or any other folder, is not it
    let none = Scratch::new("boost-none", &[("boost_1_81_0/boost/version.hpp", "")]);
    let said = kit::boost_is(&none.0, &kit).unwrap_err();
    assert!(
        said.starts_with(&format!(
            "{} does not hold Boost's headers: boost/version.hpp is not there (",
            none.0.display()
        )) && said.ends_with(
            "). Name the folder of an unpacked Boost 1.81 that holds the folder `boost`"
        ),
        "{said}"
    );
}
