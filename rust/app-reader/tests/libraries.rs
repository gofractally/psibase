//! `[lib.<name>]`: an outside library is named by the handle of its
//! archive in the file store (`handle`), and may say where the archive's
//! bytes are to be had (`locations`). The keys that named a repository's
//! commit and the hash of its archive (`git`, `commit`, `sha256`) left
//! the form and are refused by name.

use app_reader::{read, App, Origin, Role};

/// The files of a project whose service is one C++ file.
const FILES: [&str; 2] = ["service/main.cpp", "notes.md"];

/// The handle of a file of one chunk, and of a file of several.
const SMALL: &str = "bafkreiepal7yko4ii55hmdpzzfr2h7xkr6qfomupkdv5xffhxzuinodczu";
const LARGE: &str = "bafybeig7fq4fdftliv5tukd6yucn3r4efz357bg5uwasvv5nuehhb4ag2q";

fn no_text(file: &str) -> Option<Vec<u8>> {
    panic!("the reader asked for the text of {file}")
}

/// A description whose service uses the library `z`, with these lines
/// under `[lib.z]`: the table is line 4, its first key line 5.
fn with(table: &str) -> String {
    format!("account = \"x\"\n[service]\nuses = [\"z\"]\n[lib.z]\n{table}")
}

fn taken(description: &str) -> App {
    read(description.as_bytes(), FILES, &no_text).unwrap_or_else(|fault| panic!("{fault}"))
}

fn refused(description: &str) -> String {
    match read(description.as_bytes(), FILES, &no_text) {
        Ok(app) => panic!("read without a fault:\n{}", app_reader::plan(&app)),
        Err(fault) => fault.to_string(),
    }
}

/// What replaces the three keys that left, as a fault says it.
const INSTEAD: &str = "Write the handle of the library's archive, as `psibase files id` prints it (handle = \"bafy...\"), and where the archive's bytes are to be had (locations = [\"https://...\"])";

/// The handle alone names the library; its layout is the usual one.
/// Locations are kept in the order written, and the plan says both.
#[test]
fn an_outside_library_is_named_by_the_handle_of_its_archive() {
    let app = taken(&with(&format!("handle = \"{SMALL}\"\n")));
    assert_eq!(app.libraries.len(), 1);
    assert_eq!(
        (app.libraries[0].name.as_str(), &app.libraries[0].used_by),
        ("z", &vec![Role::Service])
    );
    assert_eq!(
        app.libraries[0].origin,
        Origin::Outside {
            handle: SMALL.to_string(),
            locations: Vec::new(),
            include: "include".to_string(),
            include_as: None,
            sources: None,
            defines: Vec::new(),
        }
    );
    let plan = app_reader::plan(&app);
    assert!(
        plan.contains(&format!(
            "library   z: the archive {SMALL}\n          headers: include/\n"
        )),
        "{plan}"
    );

    let app = taken(&with(&format!(
        "locations = [\"https://example.invalid/b/z.tar.gz\", \"https://example.invalid/a/z.tar.gz\"]\nhandle = \"{LARGE}\"\ninclude = \"inc\"\n"
    )));
    let Origin::Outside {
        handle, locations, ..
    } = &app.libraries[0].origin
    else {
        panic!("z is an outside library");
    };
    assert_eq!(handle, LARGE);
    assert_eq!(
        *locations,
        [
            "https://example.invalid/b/z.tar.gz",
            "https://example.invalid/a/z.tar.gz"
        ]
    );
    let plan = app_reader::plan(&app);
    assert!(
        plan.contains(&format!(
            "library   z: the archive {LARGE}\n          to be had from https://example.invalid/b/z.tar.gz\n          to be had from https://example.invalid/a/z.tar.gz\n          headers: inc/\n"
        )),
        "{plan}"
    );
    // (a list of none is no location)
    let app = taken(&with(&format!("handle = \"{SMALL}\"\nlocations = []\n")));
    assert!(
        matches!(&app.libraries[0].origin, Origin::Outside { locations, .. } if locations.is_empty())
    );
}

/// A handle is one the file store gives: 59 characters, the text of a
/// content id of version 1 with a sha2-256 digest, of a raw leaf
/// (`bafkrei...`) or of a node (`bafybei...`). Anything else is refused,
/// with the line.
#[test]
fn a_handle_is_one_the_file_store_gives() {
    for handle in [
        "bafkreiaaaebagbafaydqqcikbmga2dqpcaireeyuculbogazdinryhi6d4",
        "bafybeiaaaebagbafaydqqcikbmga2dqpcaireeyuculbogazdinryhi6d4",
    ] {
        taken(&with(&format!("handle = \"{handle}\"\n")));
    }
    let capitals = SMALL.to_uppercase();
    let (short, long) = (&SMALL[..58], format!("{SMALL}a"));
    // (its last character carries two bits that are not zero)
    let loose = format!("{}v", &SMALL[..58]);
    for handle in [
        "main",
        // a hash, and the id of version 0
        "8f02ff853b88477a760df9c963a3feea8fa057328f50ebdb94a7be6886b862cd",
        "QmYwAPJzv5CZsnA625s3Xf2nemtYgPpHdWEz79ojWnPbdG",
        "https://example.invalid/z.tar.gz",
        capitals.as_str(),
        short,
        long.as_str(),
        loose.as_str(),
        // of another kind of node, with another hash, of another
        // version, with a digest of another length
        "bafyreiaaaebagbafaydqqcikbmga2dqpcaireeyuculbogazdinryhi6d4",
        "bafkrgiaaaebagbafaydqqcikbmga2dqpcaireeyuculbogazdinryhi6d4",
        "babkreiaaaebagbafaydqqcikbmga2dqpcaireeyuculbogazdinryhi6d4",
        "bafkreiiaaebagbafaydqqcikbmga2dqpcaireeyuculbogazdinryhi6d4",
    ] {
        assert_eq!(
            refused(&with(&format!("# the archive\nhandle = \"{handle}\"\n"))),
            format!("app.toml line 6: [lib.z] handle is a handle of the file store, as `psibase files id` prints one: 59 characters that begin with bafkrei or bafybei; `{handle}` is not one")
        );
    }
    for written in ["5", "\"\"", "[\"bafy\"]"] {
        assert_eq!(
            refused(&with(&format!("handle = {written}\n"))),
            "app.toml line 5: [lib.z] handle is a text in quotes"
        );
    }
}

/// THE KEYS THAT NAMED A COMMIT LEFT THE FORM. `git`, `commit` and
/// `sha256` are each refused by name, with the line, and the fault says
/// what is written instead.
#[test]
fn the_keys_that_named_a_commit_are_refused() {
    let why = [
        ("git", "a library is named by the handle of its archive, and where the bytes are kept is a location"),
        ("commit", "the handle names the archive's bytes, whichever commit they are of"),
        ("sha256", "the handle holds the archive to its bytes, as the hash did"),
    ];
    for (key, why) in why {
        // beside a handle, after it
        assert_eq!(
            refused(&with(&format!("handle = \"{SMALL}\"\n{key} = \"0123\"\n"))),
            format!("app.toml line 6: [lib.z] has the key `{key}`, which is no longer one: {why}. {INSTEAD}")
        );
        // with no handle, and whatever its value is
        assert_eq!(
            refused(&with(&format!("{key} = 5\n"))),
            format!("app.toml line 5: [lib.z] has the key `{key}`, which is no longer one: {why}. {INSTEAD}")
        );
    }
    // (a table as it was written before: the first of the three is named)
    assert!(refused(&with(
        "git = \"https://example.org/z\"\ncommit = \"0123456789abcdef0123456789abcdef01234567\"\nsha256 = \"0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef\"\n"
    ))
    .starts_with("app.toml line 5: [lib.z] has the key `git`, which is no longer one: "));
}

/// A table with no handle names no library, with locations or without.
#[test]
fn a_library_table_says_its_handle() {
    let said = "app.toml line 4: [lib.z] has no `handle`. An outside library is named by the handle of its archive in the file store (handle = \"bafy...\"); where the archive's bytes are to be had is said beside it (locations)";
    assert_eq!(
        refused(&with(
            "locations = [\"https://example.invalid/z.tar.gz\"]\n"
        )),
        said
    );
    assert_eq!(refused(&with("")), said);
    assert_eq!(refused(&with("include = \"inc\"\n")), said);
}

/// Locations are a list of texts, none of them empty.
#[test]
fn locations_are_a_list_of_texts() {
    for written in [
        "\"https://example.invalid/z.tar.gz\"",
        "[\"\"]",
        "[5]",
        "[\"https://example.invalid/z.tar.gz\", \"\"]",
        "true",
    ] {
        assert_eq!(
            refused(&with(&format!(
                "handle = \"{SMALL}\"\nlocations = {written}\n"
            ))),
            "app.toml line 6: [lib.z] locations is a list of texts in quotes: [\"one\", \"two\"]"
        );
    }
}

/// A key that is not known is refused, and told the keys there are; a
/// library that is named and is nowhere is told the two ways to have one.
#[test]
fn a_key_of_a_library_that_is_not_known() {
    assert_eq!(
        refused(&with(&format!("handle = \"{SMALL}\"\nlink = \"-lz\"\n"))),
        "app.toml line 6: [lib.z] has no key `link`. A library's keys are: handle, locations, and where it departs from the usual layout include, include-as, sources, defines"
    );
    assert_eq!(
        refused("account = \"x\"\n[service]\nuses = [\"tally\"]\n"),
        "app.toml line 3: [service] uses `tally`, and there is no folder `libraries/tally/` and no table [lib.tally]. A library of your own goes in that folder; an outside one gets the table, with the handle of its archive"
    );
}
