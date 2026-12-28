//! An outside library a C++ part uses: its archive is taken from a folder
//! that is named, held to the handle its table names it by, and unpacked
//! by the build itself.
//!
//! Nothing is fetched by these tests and no program is run: each archive
//! is a small one the test makes (tests/packed), written into a folder
//! of its own under the build's scratch folder and removed when the test
//! ends.

mod packed;

use app_build::outside::{archive, file_name, take, Taken, ARCHIVES_VARIABLE};
use app_build::{Library, Origin, Role};
use packed::{Entry, LOCATION, OF_A_COMMIT};
use std::fs;
use std::path::{Path, PathBuf};

/// The folders of one test: `archives`, and `built`.
struct Scratch(PathBuf);

impl Scratch {
    fn new(name: &str) -> Scratch {
        let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("outside-{name}"));
        if dir.exists() {
            fs::remove_dir_all(&dir).unwrap();
        }
        fs::create_dir_all(dir.join("archives")).unwrap();
        Scratch(dir)
    }

    /// The archive of the library `z`, with these bytes, under the name
    /// their handle gives it: where it is.
    fn archive(&self, bytes: &[u8]) -> PathBuf {
        self.archive_as(&packed::handle(bytes), bytes)
    }

    /// These bytes as the archive of the library `z` that `handle`
    /// names, whether it is their handle or not: where it is.
    fn archive_as(&self, handle: &str, bytes: &[u8]) -> PathBuf {
        let file = self.0.join("archives").join(file_name("z", handle));
        fs::write(&file, bytes).unwrap();
        file
    }

    fn built(&self) -> PathBuf {
        self.0.join("built")
    }

    /// Where the library `z` whose archive `handle` names is unpacked.
    fn tree(&self, handle: &str) -> PathBuf {
        self.built().join("outside").join(format!("z-{handle}"))
    }

    fn read(&self, handle: &str, path: &str) -> String {
        let file = self.tree(handle).join(path);
        fs::read_to_string(&file).unwrap_or_else(|e| panic!("{}: {e}", file.display()))
    }

    /// Everything under `built/outside`, by its path there, in order.
    fn unpacked(&self) -> Vec<String> {
        fn under(folder: &Path, within: &str, out: &mut Vec<String>) {
            let Ok(entries) = fs::read_dir(folder) else {
                return;
            };
            for entry in entries {
                let entry = entry.unwrap();
                let path = format!("{within}{}", entry.file_name().to_string_lossy());
                if entry.path().is_dir() {
                    under(&entry.path(), &format!("{path}/"), out);
                } else {
                    out.push(path);
                }
            }
        }
        let mut all = Vec::new();
        under(&self.built().join("outside"), "", &mut all);
        all.sort();
        all
    }
}

impl Scratch {
    /// What `built/outside` holds, files and folders: the names.
    fn left(&self) -> Vec<String> {
        match fs::read_dir(self.built().join("outside")) {
            Ok(entries) => entries
                .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
                .collect(),
            Err(_) => Vec::new(),
        }
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

/// A library's archive as a host makes it of a commit: the record that
/// holds the commit's id, the one top folder, and below it the headers,
/// the sources, and files that are neither.
fn of_a_library() -> Vec<u8> {
    packed::archive(&[
        OF_A_COMMIT,
        Entry::Folder("z-0123456/"),
        Entry::File("z-0123456/README", "read me\n"),
        Entry::Folder("z-0123456/inc/"),
        Entry::File("z-0123456/inc/z.h", "// z.h\n"),
        Entry::Folder("z-0123456/src/"),
        Entry::File("z-0123456/src/b.cpp", "// b\n"),
        Entry::File("z-0123456/src/a.c", "// a\n"),
        Entry::File("z-0123456/src/inner.h", "// inner\n"),
        Entry::Split("z-0123456/src/deep", "d.c", "// d\n"),
        Entry::File("z-0123456/tools/t.c", "// t\n"),
    ])
}

/// AN OUTSIDE LIBRARY IS TAKEN FROM ITS ARCHIVE: the file of the named
/// folder that is named for the library and its handle, held to that
/// handle, and unpacked into `<built>/outside/<name>-<handle>`
/// without the archive's one top folder. The sources are the ones the
/// table lists, in its order; where it lists none, every `.c` and `.cpp`
/// file under `src/`, in order, and no file from anywhere else.
///
/// IT IS UNPACKED ANEW EACH TIME: a file that was changed or added in
/// the unpacked tree since is not there after the next build.
#[test]
fn an_outside_library_is_taken_from_its_archive_and_unpacked() {
    let scratch = Scratch::new("taken");
    let bytes = of_a_library();
    let handle = packed::handle(&bytes);
    let file = scratch.archive(&bytes);
    // (the handle is the one the file store gives a file of one chunk)
    assert!(
        handle.len() == 59 && handle.starts_with("bafkrei"),
        "{handle}"
    );
    assert_eq!(
        file_name(
            "z",
            "bafkreiepal7yko4ii55hmdpzzfr2h7xkr6qfomupkdv5xffhxzuinodczu"
        ),
        "z-bafkreiepal7yko4ii55hmdpzzfr2h7xkr6qfomupkdv5xffhxzuinodczu.tar.gz"
    );
    assert_eq!(
        file,
        scratch
            .0
            .join("archives")
            .join(format!("z-{handle}.tar.gz"))
    );
    assert_eq!(ARCHIVES_VARIABLE, "APP_BUILD_ARCHIVES");

    let listed = packed::library("z", &handle, "inc", Some(&["src/b.cpp", "src/a.c"]));
    assert_eq!(
        archive(&listed, Some(&scratch.0.join("archives"))).unwrap(),
        file
    );
    let taken = take(&listed, &file, &scratch.built()).unwrap_or_else(|said| panic!("{said}"));
    assert_eq!(
        taken,
        Taken {
            name: "z".to_string(),
            folder: scratch.tree(&handle),
            include: scratch.tree(&handle).join("inc"),
            sources: vec!["src/b.cpp".to_string(), "src/a.c".to_string()],
            defines: vec!["A=1".to_string(), "B".to_string()],
        }
    );
    let tree = format!("z-{handle}");
    assert_eq!(
        scratch.unpacked(),
        [
            "README",
            "inc/z.h",
            "src/a.c",
            "src/b.cpp",
            "src/deep/d.c",
            "src/inner.h",
            "tools/t.c"
        ]
        .map(|path| format!("{tree}/{path}"))
    );
    assert_eq!(scratch.read(&handle, "inc/z.h"), "// z.h\n");
    assert_eq!(scratch.read(&handle, "src/deep/d.c"), "// d\n");

    // changed and added since: gone with the next build
    fs::write(scratch.tree(&handle).join("src/a.c"), "// mine\n").unwrap();
    fs::write(scratch.tree(&handle).join("src/more.c"), "// more\n").unwrap();
    let unsaid = packed::library("z", &handle, "inc", None);
    let taken = take(&unsaid, &file, &scratch.built()).unwrap_or_else(|said| panic!("{said}"));
    assert_eq!(taken.sources, ["src/a.c", "src/b.cpp", "src/deep/d.c"]);
    assert_eq!(scratch.read(&handle, "src/a.c"), "// a\n");
    assert!(!scratch.tree(&handle).join("src/more.c").exists());
    assert_eq!(scratch.unpacked().len(), 7);
}

/// AN ARCHIVE OF OTHER BYTES IS REFUSED BEFORE IT IS READ AS ONE: the
/// refusal names the handle it has and the handle the table names, and
/// nothing of it is unpacked. (One byte more after a whole archive: it
/// would unpack to the same files.)
#[test]
fn an_archive_of_other_bytes_is_refused_and_nothing_is_unpacked() {
    let scratch = Scratch::new("other-bytes");
    let named = packed::handle(&of_a_library());
    let mut other = of_a_library();
    other.push(0);
    let file = scratch.archive_as(&named, &other);
    let library = packed::library("z", &named, "inc", None);
    assert_eq!(
        take(&library, &file, &scratch.built()).unwrap_err(),
        format!(
            "{} is not the archive [lib.z] names: its handle is {}, and the description says \
             {named}. Nothing of it was unpacked",
            file.display(),
            packed::handle(&other)
        )
    );
    assert!(!scratch.built().exists());
}

/// NOTHING IS FETCHED. Where no folder of archives is named, or the
/// library's archive is not in the one that is, the build refuses and
/// says which file it is and where the description says its bytes are
/// to be had: every location, in the order written, or that it names
/// none.
#[test]
fn an_archive_that_is_not_there_is_never_fetched() {
    let scratch = Scratch::new("not-there");
    let handle = packed::handle(b"an archive that is nowhere");
    let library = packed::library("z", &handle, "inc", None);
    let file = format!("z-{handle}.tar.gz");
    let put = format!(
        "This build fetches nothing: put the archive's bytes into a folder, as the file {file}, \
         and name that folder with --archives or in APP_BUILD_ARCHIVES."
    );
    let how = format!("{put} The description says where they are to be had: {LOCATION}");
    assert_eq!(
        archive(&library, None).unwrap_err(),
        format!("[lib.z] is an outside library, and no folder of archives is named. {how}")
    );
    let archives = scratch.0.join("archives");
    assert_eq!(
        archive(&library, Some(&archives)).unwrap_err(),
        format!(
            "[lib.z] is an outside library, and its archive is not in the folder that is \
             named: there is no {}. {how}",
            archives.join(&file).display()
        )
    );
    // (an archive of other bytes of the same library is not its)
    let other = file_name("z", &packed::handle(b"other bytes"));
    fs::write(archives.join(other), "").unwrap();
    assert!(archive(&library, Some(&archives)).is_err());

    // two locations, and none
    let mut several = packed::library("z", &handle, "inc", None);
    let Origin::Outside { locations, .. } = &mut several.origin else {
        panic!()
    };
    locations.push("https://example.invalid/mirror/z.tar.gz".to_string());
    assert_eq!(
        archive(&several, None).unwrap_err(),
        format!(
            "[lib.z] is an outside library, and no folder of archives is named. {how}, \
             https://example.invalid/mirror/z.tar.gz"
        )
    );
    let Origin::Outside { locations, .. } = &mut several.origin else {
        panic!()
    };
    locations.clear();
    assert_eq!(
        archive(&several, None).unwrap_err(),
        format!(
            "[lib.z] is an outside library, and no folder of archives is named. {put} The \
             description names no place they are to be had from"
        )
    );

    // A library of the project has no archive.
    let own = Library {
        name: "own".to_string(),
        origin: Origin::Project {
            folder: "libraries/own".to_string(),
        },
        used_by: vec![Role::Service],
        used_by_modules: Vec::new(),
    };
    assert_eq!(
        archive(&own, Some(&archives)).unwrap_err(),
        "`own` is a folder of the project (libraries/own/), not an outside library: it has no \
         archive"
    );
}

/// WHAT AN ARCHIVE MAY HOLD is plain files and folders below its one top
/// folder. A link, a record that carries a long name, a path that steps
/// up or is absolute, an entry beside the top folder, bytes that are no
/// gzip and a tar that is cut short are each refused in words, and
/// nothing of the archive is kept: no folder of the library is left, and
/// none that was being made.
#[test]
fn an_archive_that_holds_more_than_files_and_folders_is_refused() {
    let good = [
        OF_A_COMMIT,
        Entry::Folder("z-1/"),
        Entry::File("z-1/inc/z.h", "// z.h\n"),
        Entry::File("z-1/src/a.c", "// a\n"),
    ];
    let with = |entry: Entry<'static>| {
        let mut entries: Vec<Entry> = good.iter().map(|entry| copy(entry)).collect();
        entries.push(entry);
        packed::archive(&entries)
    };
    // (the tar ends with two records of zeros; its last entry is a
    // header and one record that holds the file's five bytes)
    let whole = packed::tar(&good);
    let entries = whole.len() - 1024;
    let cut_short = packed::gzip(&whole[..entries - 512 + 3]);
    let no_end = packed::gzip(&whole[..entries]);
    let cases: Vec<(&str, Vec<u8>, &str)> = vec![
        (
            "link",
            with(Entry::Other("z-1/src/b.c", b'2', "")),
            "it holds `z-1/src/b.c`, an entry of the kind `2`: only plain files and folders \
             are taken, no link and no record that carries a long name",
        ),
        (
            "long-name",
            with(Entry::Other("././@LongLink", b'L', "z-1/src/long.c")),
            "it holds `././@LongLink`, an entry of the kind `L`: only plain files and folders \
             are taken, no link and no record that carries a long name",
        ),
        (
            "steps-up",
            with(Entry::File("z-1/../../b.c", "// b\n")),
            "it holds the path `z-1/../../b.c`, which is absolute or steps up: nothing is \
             written outside the library's own folder",
        ),
        (
            "absolute",
            with(Entry::File("/tmp/b.c", "// b\n")),
            "it holds the path `/tmp/b.c`, which is absolute or steps up: nothing is written \
             outside the library's own folder",
        ),
        (
            "beside",
            with(Entry::File("other/b.c", "// b\n")),
            "it holds `other/b.c` beside its top folder `z-1`: a library's archive has one top \
             folder and everything below it",
        ),
        (
            "beside-file",
            with(Entry::File("b.c", "// b\n")),
            "it holds `b.c` beside its top folder `z-1`: a library's archive has one top folder \
             and everything below it",
        ),
        ("cut-short", cut_short, "it is cut short in `z-1/src/a.c`"),
        ("no-end", no_end, "it does not end as a tar ends"),
    ];
    for (name, bytes, why) in cases {
        let scratch = Scratch::new(&format!("refused-{name}"));
        let file = scratch.archive(&bytes);
        let library = packed::library("z", &packed::handle(&bytes), "inc", None);
        assert_eq!(
            take(&library, &file, &scratch.built()).unwrap_err(),
            format!(
                "{} is not an archive this build unpacks: {why}. Nothing of it was kept",
                file.display()
            ),
            "{name}"
        );
        assert_eq!(scratch.left(), [""; 0], "{name}");
    }

    // bytes that are no gzip (the tar as it is)
    let scratch = Scratch::new("refused-no-gzip");
    let bytes = packed::tar(&good);
    let file = scratch.archive(&bytes);
    let library = packed::library("z", &packed::handle(&bytes), "inc", None);
    let said = take(&library, &file, &scratch.built()).unwrap_err();
    assert!(
        said.contains(" is not an archive this build unpacks: it is not compressed with gzip ("),
        "{said}"
    );
    assert_eq!(scratch.left(), [""; 0]);

    // (the archive without the entry that was added is taken)
    let scratch = Scratch::new("refused-none");
    let bytes = packed::archive(&good);
    let file = scratch.archive(&bytes);
    let library = packed::library("z", &packed::handle(&bytes), "inc", None);
    assert_eq!(
        take(&library, &file, &scratch.built()).unwrap().sources,
        ["src/a.c"]
    );
}

/// NOTHING IS REMOVED BESIDE THE LIBRARY'S OWN FOLDER. The folder a
/// library is unpacked into, which is removed before it is unpacked
/// anew, is one name below `<built>/outside`: a library whose name or
/// handle is more than one name of a path is refused before anything is
/// made or removed, and a folder such a name would reach is as it was.
/// (A description that is read holds no such name and no such handle;
/// this holds for a library however it was made.)
#[test]
fn nothing_is_removed_beside_the_librarys_own_folder() {
    let scratch = Scratch::new("one-name");
    let bytes = of_a_library();
    let handle = packed::handle(&bytes);
    let file = scratch.archive(&bytes);
    // (`<built>/outside/../kept-<handle>` is `<built>/kept-<handle>`)
    let beside = scratch.built().join(format!("kept-{handle}"));
    fs::create_dir_all(scratch.built().join("outside")).unwrap();
    fs::create_dir_all(&beside).unwrap();
    fs::write(beside.join("mine.txt"), "mine\n").unwrap();

    let library = packed::library("../kept", &handle, "inc", None);
    assert_eq!(
        take(&library, &file, &scratch.built()).unwrap_err(),
        format!(
            "[lib.../kept] with the handle `{handle}`: a library's name and its handle are each \
             one name of a path, since they name the folder its archive is unpacked into, \
             which is removed before it is unpacked anew. Nothing was made or removed"
        )
    );
    assert_eq!(
        fs::read_to_string(beside.join("mine.txt")).unwrap(),
        "mine\n"
    );
    assert_eq!(scratch.left(), [""; 0]);

    // a handle that is a path, and names that are none
    for (name, named) in [
        ("z", "x/../../kept"),
        ("", handle.as_str()),
        ("..", handle.as_str()),
    ] {
        let library = packed::library(name, named, "inc", None);
        let said = take(&library, &file, &scratch.built()).unwrap_err();
        assert!(
            said.ends_with("Nothing was made or removed"),
            "{name} {named}: {said}"
        );
        assert_eq!(scratch.left(), [""; 0]);
    }
    assert!(beside.join("mine.txt").is_file());
}

fn copy<'a>(entry: &Entry<'a>) -> Entry<'a> {
    match entry {
        Entry::File(path, text) => Entry::File(path, text),
        Entry::Split(prefix, name, text) => Entry::Split(prefix, name, text),
        Entry::Folder(path) => Entry::Folder(path),
        Entry::Other(path, kind, holds) => Entry::Other(path, *kind, holds),
    }
}

/// WHAT THE TABLE SAYS OF THE LIBRARY'S TREE IS HELD TO THAT TREE: a
/// source it lists is a `.c` or `.cpp` file there, by a path that stays
/// in the tree; its header folder is there; and where it lists no
/// sources there is at least one under `src/`.
#[test]
fn a_tables_sources_and_headers_are_held_to_the_librarys_tree() {
    let scratch = Scratch::new("held");
    let bytes = of_a_library();
    let handle = packed::handle(&bytes);
    let file = scratch.archive(&bytes);
    let tree = scratch.tree(&handle);
    for source in ["src/none.c", "src/inner.h", "src/../src/a.c", "src"] {
        let library = packed::library("z", &handle, "inc", Some(&["src/a.c", source]));
        assert_eq!(
            take(&library, &file, &scratch.built()).unwrap_err(),
            format!(
                "[lib.z] lists the source `{source}`, and the library's tree has no such .c or \
                 .cpp file ({}): a source is named by its path in the library's own tree",
                tree.join(source).display()
            )
        );
    }
    let library = packed::library("z", &handle, "include", None);
    assert_eq!(
        take(&library, &file, &scratch.built()).unwrap_err(),
        format!(
            "[lib.z] says its headers are in `include`, and the library's tree has no such \
             folder ({}). Say where they are: include = \"...\"",
            tree.join("include").display()
        )
    );

    // no source under src/, and none listed
    let bytes = packed::archive(&[
        Entry::File("z-1/inc/z.h", "// z.h\n"),
        Entry::File("z-1/lib/a.c", "// a\n"),
        Entry::File("z-1/src/notes.txt", "notes\n"),
    ]);
    let file = scratch.archive(&bytes);
    let handle = packed::handle(&bytes);
    let library = packed::library("z", &handle, "inc", None);
    assert_eq!(
        take(&library, &file, &scratch.built()).unwrap_err(),
        format!(
            "[lib.z] lists no sources, and the library's tree has no .c or .cpp file under \
             `src/` ({}). Say which files are compiled: sources = [\"...\"]",
            scratch.tree(&handle).display()
        )
    );
    let library = packed::library("z", &handle, "inc", Some(&["lib/a.c"]));
    assert_eq!(
        take(&library, &file, &scratch.built()).unwrap().sources,
        ["lib/a.c"]
    );
}
