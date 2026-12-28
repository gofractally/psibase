//! psibase's library, compiled by this build into a cache: what is
//! planned, what names an entry of the cache, what is made and what is
//! kept, and when the build stops.
//!
//! No compiler is run by these tests, and none is looked for: the
//! toolchain and the psibase tree are the small ones of tests/fake. Each
//! test has a folder of its own under the build's scratch folder, the
//! cache with it, and removes it when it ends. (tests/real.rs runs the
//! real toolchain on the real tree.)

mod fake;
mod script;

use app_build::library::{make, version_of, Changed, Done, Plan};
use fake::{is_a_key, names, Set, KIT, LIBC, SOURCES};
use std::fs;
use std::path::{Path, PathBuf};

fn text_of(file: &str) -> String {
    let tree = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    fs::read_to_string(tree.join(file)).unwrap_or_else(|e| panic!("{file}: {e}"))
}

// ---- what is planned ------------------------------------------------------------

const BEGINS: &str = "--target=wasm32-wasip1 --sysroot=<toolchain>/share/wasi-sysroot";
const PSIO: &str = "-DPSIO_EXCEPTIONS_ENABLED=0 -DPSIO_HAVE_SIMDJSON=0
    -DPSIO_CODEC_ABORT_HANDLER=psibase_psio_codec_abort";
const FOLDERS: &str = "-I<tree>/services/one/include -I<tree>/lib/include
    -I<tree>/psio/include -I<boost>";
const ENDS: &str = "-msign-ext -mnontrapping-fptoint -mbulk-memory -mwide-arithmetic
    -fno-exceptions -DCOMPILING_WASM -mthread-model single -O3";

/// EVERY SOURCE THE KIT NAMES IS COMPILED BY THE WORDS A SERVICE'S OWN
/// SOURCE IS, into the cache: a library that is given the kit's headers
/// gets PSIO's defines, its own and every header folder; one that is not
/// gets none of them. A `.c` file is compiled by the C compiler, which is
/// told no C++ standard. Nothing is made by planning.
#[test]
fn the_library_is_planned_from_the_kit() {
    let set = Set::new("plan");
    let plan = set.plan();
    let toolchain = set.at("toolchain");

    // the programs are the tree's own three
    let cmake = text_of("wasm/toolchain.cmake");
    for program in [
        "set(CMAKE_C_COMPILER ${WASI_SDK_PREFIX}/bin/clang)",
        "set(CMAKE_CXX_COMPILER ${WASI_SDK_PREFIX}/bin/clang++)",
        "set(CMAKE_AR ${WASI_SDK_PREFIX}/bin/llvm-ar)",
    ] {
        assert!(cmake.contains(program), "{program}");
    }
    assert_eq!(plan.archiver, toolchain.join("bin/llvm-ar"));

    let sources: Vec<(&str, &str)> = plan
        .objects
        .iter()
        .map(|object| (object.library.as_str(), object.source.as_str()))
        .collect();
    assert_eq!(
        sources,
        [
            ("one", "lib/src/a.cpp"),
            ("one", "lib/src/b.c"),
            ("two", "two/t.cpp"),
            ("plain", "plain/p.cpp"),
            ("c-changed", "other/m.cpp"),
        ]
    );
    for object in &plan.objects {
        assert!(is_a_key(&object.key), "{}", object.key);
    }
    let [a, b, t, p, m] = &plan.objects[..] else {
        panic!()
    };
    let made = |key: &str, name: &str| set.at("cache").join("objects").join(key).join(name);

    assert_eq!(a.program, toolchain.join("bin/clang++"));
    assert_eq!(
        a.args,
        set.words(&format!(
            "{BEGINS} {PSIO} -DTOLD {FOLDERS} -std=c++23 {ENDS}
             -o <cache>/objects/{}/a.cpp.o -c <tree>/lib/src/a.cpp",
            a.key
        ))
    );
    assert_eq!(a.file, made(&a.key, "a.cpp.o"));
    assert_eq!(
        a.to_string(),
        format!(
            "[library one] lib/src/a.cpp: {} {}",
            a.program.display(),
            a.args.join(" ")
        )
    );

    assert_eq!(b.program, toolchain.join("bin/clang"));
    assert_eq!(
        b.args,
        set.words(&format!(
            "{BEGINS} {PSIO} -DTOLD {FOLDERS} {ENDS}
             -o <cache>/objects/{}/b.c.o -c <tree>/lib/src/b.c",
            b.key
        ))
    );

    // (no define of its own)
    assert_eq!(
        t.args,
        set.words(&format!(
            "{BEGINS} {PSIO} {FOLDERS} -std=c++23 {ENDS}
             -o <cache>/objects/{}/t.cpp.o -c <tree>/two/t.cpp",
            t.key
        ))
    );

    // given nothing: as the tree compiles its allocator
    for (object, name, source) in [(p, "p.cpp.o", "plain/p.cpp"), (m, "m.cpp.o", "other/m.cpp")] {
        assert_eq!(object.program, toolchain.join("bin/clang++"));
        assert_eq!(
            object.args,
            set.words(&format!(
                "{BEGINS} -std=c++23 {ENDS} -o <cache>/objects/{}/{name} -c <tree>/{source}",
                object.key
            ))
        );
    }

    // the libraries, each of its objects in the kit's order
    let of: Vec<(&str, Vec<PathBuf>, Option<Changed>)> = plan
        .archives
        .iter()
        .map(|archive| {
            (
                archive.name.as_str(),
                archive.objects.clone(),
                archive.changes.clone(),
            )
        })
        .collect();
    assert_eq!(
        of,
        [
            ("one", vec![a.file.clone(), b.file.clone()], None),
            ("two", vec![t.file.clone()], None),
            ("plain", vec![p.file.clone()], None),
            (
                "c-changed",
                vec![m.file.clone()],
                Some(Changed {
                    from: set.at(LIBC),
                    without: "dlmalloc.o".to_string()
                })
            ),
        ]
    );
    assert!(is_a_key(&plan.key));
    assert_eq!(plan.folder, set.at("cache").join("library").join(&plan.key));
    // and one line that says what made them
    assert_eq!(
        plan.made_by(),
        format!(
            "compiled by app-build, cache entry {}: every source's bytes, the words the \
             compiler was given, and the toolchain `clang version 1 (made for a test)`",
            plan.key
        )
    );

    // nothing was made, and nothing was run but the question
    assert!(!set.at("cache").exists());
    assert_eq!(set.compiled(), [""; 0]);
}

/// What the toolchain says it is: what its compiler answers, and its
/// file VERSION (the two the tree's own build files a compiled library
/// under). A folder with no compiler is not a toolchain.
#[test]
fn the_toolchain_says_what_it_is() {
    assert!(text_of("wasm/CMakeLists.txt").contains("${WASI_SDK_PREFIX}/VERSION"));
    let set = Set::new("version");
    let toolchain = set.at("toolchain");
    assert_eq!(
        version_of(&toolchain).unwrap(),
        "clang version 1 (made for a test)\n1.0\n"
    );
    fs::remove_file(toolchain.join("VERSION")).unwrap();
    assert_eq!(
        version_of(&toolchain).unwrap(),
        "clang version 1 (made for a test)\n"
    );

    let none = set.at("tree");
    let said = version_of(&none).unwrap_err();
    assert!(
        said.starts_with(&format!(
            "{} is not a toolchain this build can use: {}/bin/clang++ could not be run (",
            none.display(),
            none.display()
        )),
        "{said}"
    );
}

// ---- what names an entry of the cache ---------------------------------------------

/// The sources whose object has another name in `now` than in `before`.
fn compiled_again(before: &Plan, now: &Plan) -> Vec<String> {
    assert_eq!(before.objects.len(), now.objects.len());
    before
        .objects
        .iter()
        .zip(&now.objects)
        .filter(|(before, now)| before.key != now.key)
        .map(|(_, now)| now.source.clone())
        .collect()
}

/// AN OBJECT IS NAMED BY EVERYTHING ITS BYTES FOLLOW FROM, AND BY NOTHING
/// ELSE. One changed byte of a source names that source's object anew
/// and no other; a file beside a source, those of its folder; a header of
/// the kit, every source that is given the headers; a word of the
/// command, the sources that are given it; what the toolchain says it
/// is, all of them. Set back, each has the name it had. The libraries'
/// name follows every object's, and the toolchain's library that is
/// changed.
#[test]
fn what_the_key_follows() {
    let set = Set::new("key");
    let first = set.plan();
    // (planned again with nothing changed: the same in every word)
    assert_eq!(set.plan(), first);

    let with_headers = ["lib/src/a.cpp", "lib/src/b.c", "two/t.cpp"];
    let cases: [(&str, &str, &[&str]); 11] = [
        // one byte of one source
        ("tree/lib/src/a.cpp", "// A\n", &["lib/src/a.cpp"]),
        ("tree/plain/p.cpp", "// q\n", &["plain/p.cpp"]),
        // a file beside sources, which one of them may ask for in quotes
        (
            "tree/lib/src/a.hpp",
            "// Beside a\n",
            &["lib/src/a.cpp", "lib/src/b.c"],
        ),
        // a header of psibase, a service's interface, a header of PSIO,
        // and a header that was not there
        ("tree/lib/include/one.hpp", "// One\n", &with_headers),
        (
            "tree/services/one/include/services/One.hpp",
            "// one\n",
            &with_headers,
        ),
        ("tree/psio/include/psio/x.hpp", "// X\n", &with_headers),
        ("tree/lib/include/deep/new.hpp", "", &with_headers),
        // which Boost it is
        (
            "boost/boost/version.hpp",
            "#define BOOST_LIB_VERSION \"1_81\"\n\n",
            &with_headers,
        ),
        // a word of the command: one library's define
        (
            "tree/libraries/psibase/kit.toml",
            &KIT.replace("[\"TOLD\"]", "[\"TOLD\", \"MORE\"]"),
            &["lib/src/a.cpp", "lib/src/b.c"],
        ),
        // what the toolchain says it is
        ("toolchain/says", "clang version 2\n", &SOURCES),
        ("toolchain/VERSION", "1.1\n", &SOURCES),
    ];
    for (file, text, again) in cases {
        let was = fs::read_to_string(set.at(file)).ok();
        set.write(file, text);
        let now = set.plan();
        assert_eq!(compiled_again(&first, &now), again, "{file}");
        assert_ne!(now.key, first.key, "{file}");
        assert_ne!(now.folder, first.folder, "{file}");
        // set back: every name as it was
        match was {
            Some(was) => set.write(file, &was),
            None => fs::remove_file(set.at(file)).unwrap(),
        }
        assert_eq!(set.plan(), first, "{file}");
    }

    // The toolchain's library that is changed, and which member leaves
    // it: no object follows from either, the libraries do.
    for (file, text) in [
        (
            LIBC,
            "dlmalloc.o theirs\nmemcpy.o theirs\nmore.o theirs\n".to_string(),
        ),
        (
            "tree/libraries/psibase/kit.toml",
            KIT.replace("dlmalloc.o", "memcpy.o"),
        ),
    ] {
        let was = set.read(file);
        set.write(file, &text);
        let now = set.plan();
        assert_eq!(compiled_again(&first, &now), [""; 0], "{file}");
        assert_ne!(now.key, first.key, "{file}");
        set.write(file, &was);
    }

    // Boost is a release: the file that says its version stands for all
    // of it, and no other file of it is read.
    set.write("boost/boost/any.hpp", "// changed\n");
    assert_eq!(set.plan(), first);
}

// ---- what is made, and what is kept -------------------------------------------------

fn all_compiled() -> Vec<String> {
    SOURCES.iter().map(|source| source.to_string()).collect()
}

/// THE LIBRARY IS MADE ONCE AND KEPT. The first build compiles every
/// source and puts the libraries together; the changed one is the
/// toolchain's with its member taken out and psibase's put in. The next
/// build finds all of it and runs nothing. A source with one changed
/// byte is the one source that is compiled again, and the libraries are
/// put together anew beside the old ones; set back, what was made before
/// is found again.
#[test]
fn the_library_is_made_once_and_kept() {
    let set = Set::new("made");
    let first = set.plan();
    let mut said: Vec<String> = Vec::new();
    let done = make(&first, 2, &mut |line| said.push(line.to_string())).unwrap();
    assert_eq!(
        done,
        Done {
            compiled: all_compiled(),
            kept: 0,
            archived: true
        }
    );
    let mut ran = set.compiled();
    ran.sort();
    let mut all = all_compiled();
    all.sort();
    assert_eq!(ran, all);

    // each object where the plan says, by the compiler of its language
    let object = |plan: &Plan, at: usize| fs::read_to_string(&plan.objects[at].file).unwrap();
    assert_eq!(object(&first, 0), "by clang++\n// a\n");
    assert_eq!(object(&first, 1), "by clang\n// b\n");
    // (and nothing left beside one that was being written)
    assert_eq!(names(first.objects[0].file.parent().unwrap()), ["a.cpp.o"]);

    // the libraries, in one folder that has its name
    assert_eq!(names(&set.at("cache/library")), [first.key.clone()]);
    assert_eq!(
        names(&first.folder),
        ["libc-changed.a", "libone.a", "libplain.a", "libtwo.a"]
    );
    let library = |plan: &Plan, name: &str| fs::read_to_string(plan.folder.join(name)).unwrap();
    assert_eq!(
        library(&first, "libone.a"),
        "a.cpp.o by clang++|// a|\nb.c.o by clang|// b|\n"
    );
    assert_eq!(
        library(&first, "libc-changed.a"),
        "memcpy.o theirs\nm.cpp.o by clang++|// m|\n"
    );
    // and the toolchain's own is as it was
    assert_eq!(set.read(LIBC), "dlmalloc.o theirs\nmemcpy.o theirs\n");

    // Every command was said before it was run: the compiles as the plan
    // has them, then the toolchain's library is asked for its members,
    // then the libraries are put together.
    let compiles: Vec<String> = first.objects.iter().map(|o| o.to_string()).collect();
    assert_eq!(said[1..6], compiles);
    let ar = set.at("toolchain/bin/llvm-ar").display().to_string();
    assert_eq!(
        said[0],
        format!("[library] {ar} t {}", set.at(LIBC).display())
    );
    let did: Vec<&str> = said[6..]
        .iter()
        .map(|line| {
            let line = line.strip_prefix("[library] ").unwrap();
            match line.strip_prefix(&format!("{ar} ")) {
                Some(rest) => rest.split(' ').next().unwrap(),
                None => line.split(' ').next().unwrap(),
            }
        })
        .collect();
    assert_eq!(did, ["rcs", "rcs", "rcs", "copy", "d", "t", "rs"]);
    assert!(
        said[6].ends_with(&format!(
            "/libone.a {} {}",
            first.objects[0].file.display(),
            first.objects[1].file.display()
        )),
        "{}",
        said[6]
    );
    assert!(
        said[10].ends_with("/libc-changed.a dlmalloc.o"),
        "{}",
        said[10]
    );

    // THE NEXT BUILD: all of it is there, and nothing is run or said.
    let mut said: Vec<String> = Vec::new();
    let done = make(&set.plan(), 2, &mut |line| said.push(line.to_string())).unwrap();
    assert_eq!(
        done,
        Done {
            compiled: Vec::new(),
            kept: 5,
            archived: false
        }
    );
    assert_eq!(said, [""; 0]);
    assert_eq!(set.compiled().len(), 5);

    // ONE BYTE OF ONE SOURCE: that source is compiled, and no other.
    set.write("tree/lib/src/a.cpp", "// A\n");
    let second = set.plan();
    let done = make(&second, 2, &mut |_| ()).unwrap();
    assert_eq!(
        done,
        Done {
            compiled: vec!["lib/src/a.cpp".to_string()],
            kept: 4,
            archived: true
        }
    );
    assert_eq!(set.compiled().len(), 6);
    assert_eq!(set.compiled()[5], "lib/src/a.cpp");
    assert_eq!(
        library(&second, "libone.a"),
        "a.cpp.o by clang++|// A|\nb.c.o by clang|// b|\n"
    );
    // (nothing is taken out of the cache: the old libraries are there,
    // as they were)
    let mut both = vec![first.key.clone(), second.key.clone()];
    both.sort();
    assert_eq!(names(&set.at("cache/library")), both);
    assert_eq!(
        library(&first, "libone.a"),
        "a.cpp.o by clang++|// a|\nb.c.o by clang|// b|\n"
    );

    // SET BACK: what was made before is found again.
    set.write("tree/lib/src/a.cpp", "// a\n");
    let third = set.plan();
    assert_eq!(third, first);
    let done = make(&third, 2, &mut |_| ()).unwrap();
    assert_eq!(
        done,
        Done {
            compiled: Vec::new(),
            kept: 5,
            archived: false
        }
    );
    assert_eq!(set.compiled().len(), 6);
}

// ---- when the build stops ---------------------------------------------------------

/// THE MEMBER THAT MUST LEAVE THE TOOLCHAIN'S LIBRARY IS THERE, ONCE, OR
/// THE BUILD STOPS IN WORDS before anything is compiled
/// (gofractally/psibase#3483): with the member left in, a service would
/// be linked with the toolchain's and not psibase's, and nothing would
/// say so. A toolchain that names its members otherwise is the case.
#[test]
fn a_toolchain_library_without_the_member_stops_the_build() {
    let set = Set::new("member");
    let from = set.at(LIBC).display().to_string();

    // named otherwise
    set.write(LIBC, "dlmalloc.c.o theirs\nmemcpy.o theirs\n");
    assert_eq!(
        make(&set.plan(), 2, &mut |_| ()).unwrap_err(),
        format!(
            "the toolchain's libc.a has no member `dlmalloc.o` ({from}), so psibase's library \
             `c-changed` cannot be made: it is that library with this member taken out and \
             psibase's own put in. With the member left in, a service is linked with the \
             toolchain's and not psibase's, and nothing says so (gofractally/psibase#3483). \
             Members of a like name: dlmalloc.c.o. Nothing was compiled"
        )
    );
    assert_eq!(set.compiled(), [""; 0]);
    assert!(!set.at("cache").exists());

    // nothing like it at all
    set.write(LIBC, "memcpy.o theirs\n");
    let said = make(&set.plan(), 2, &mut |_| ()).unwrap_err();
    assert!(
        said.ends_with("Members of a like name: none. Nothing was compiled"),
        "{said}"
    );

    // there twice: taking one out would leave the other
    set.write(
        LIBC,
        "dlmalloc.o theirs\nmemcpy.o theirs\ndlmalloc.o theirs\n",
    );
    assert_eq!(
        make(&set.plan(), 2, &mut |_| ()).unwrap_err(),
        format!(
            "the toolchain's libc.a holds the member `dlmalloc.o` 2 times ({from}): taking one \
             out would leave another, so psibase's library `c-changed` cannot be made \
             (gofractally/psibase#3483). Nothing was compiled"
        )
    );
    assert_eq!(set.compiled(), [""; 0]);
    assert!(!set.at("cache").exists());

    // and a toolchain with no such library is not planned for
    fs::remove_file(set.at(LIBC)).unwrap();
    let said = set.planned().unwrap_err();
    assert!(
        said.starts_with(&format!(
            "the toolchain has no libc.a, which psibase's library `c-changed` is a changed \
             copy of ({from}: "
        )),
        "{said}"
    );
}

/// A source that does not compile stops the build, with the command and
/// what the compiler said. Its object is not in the cache, no library is
/// made, and no source after it is compiled. So for a compiler that ends
/// well and leaves nothing.
#[test]
fn a_compile_that_fails_stops_the_build() {
    for (case, text, ended) in [
        ("fails", "// DOES NOT COMPILE\n", "exit status: 1"),
        ("nothing", "// LEAVES NOTHING\n", "exit status: 0"),
    ] {
        let set = Set::new(&format!("compile-{case}"));
        set.write("tree/lib/src/b.c", text);
        let plan = set.plan();
        let b = &plan.objects[1];
        let said = if case == "fails" {
            format!("\n{}:1:1: error: no", set.at("tree/lib/src/b.c").display())
        } else {
            "\n".to_string()
        };
        assert_eq!(
            make(&plan, 1, &mut |_| ()).unwrap_err(),
            format!(
                "[library one] lib/src/b.c failed: the command ended with {ended}, and it left \
                 no object. The command, and what it said:\n{b}{said}"
            )
        );
        // one at a time: the one before it, and it
        assert_eq!(set.compiled(), ["lib/src/a.cpp", "lib/src/b.c"]);
        assert_eq!(names(b.file.parent().unwrap()), [""; 0]);
        assert_eq!(names(&set.at("cache/library")), [""; 0]);

        // the source mended: the one that was compiled is kept
        set.write("tree/lib/src/b.c", "// b\n");
        let done = make(&set.plan(), 1, &mut |_| ()).unwrap();
        assert_eq!(
            (done.kept, done.compiled.len(), done.archived),
            (1, 4, true)
        );
    }
}
