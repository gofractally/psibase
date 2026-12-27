//! Lists the vector files for the tests: the tester gives a test module
//! files by name but no folder listing, so the names are fixed at build:
//! one generated test per vector file.

fn names(dir: &str, ending: &str) -> String {
    println!("cargo:rerun-if-changed={dir}");
    let mut names: Vec<String> = std::fs::read_dir(dir)
        .map(|entries| {
            entries
                .filter_map(|e| e.ok())
                .map(|e| e.file_name().to_string_lossy().to_string())
                .filter(|n| n.ends_with(ending))
                .collect()
        })
        .unwrap_or_default();
    names.sort();
    names.join(",")
}

/// One test per vector file, so that one vector can be run alone.
fn tests(folder: &str, prefix: &str, names: &str) -> String {
    names
        .split(',')
        .filter(|n| !n.is_empty())
        .map(|n| {
            let id: String = n
                .trim_end_matches(".vec.json")
                .chars()
                .map(|c| if c.is_ascii_alphanumeric() { c } else { '_' })
                .collect();
            format!("#[test]\nfn {prefix}{id}() {{\n    play(\"{folder}\", \"{n}\");\n}}\n")
        })
        .collect()
}

/// One test per stage 2 vector (`vectors/stage2/*.vec.json`), played or
/// said not to be by `tests/src/stage2.rs` (`stage2_<name>`, by `play`);
/// and one per stage 2 vector of the package's own (`tests/vectors-2`),
/// each played whole (`own2_<name>`, by `play_own`).
fn stage2(names: &str, prefix: &str, play: &str) -> String {
    names
        .split(',')
        .filter(|n| !n.is_empty())
        .map(|n| {
            let name = n.trim_end_matches(".vec.json");
            let id: String = name
                .chars()
                .map(|c| if c.is_ascii_alphanumeric() { c } else { '_' })
                .collect();
            format!("#[test]\nfn {prefix}{id}() {{\n    {play}(\"{name}\");\n}}\n")
        })
        .collect()
}

/// One test per file of the tested model's own answers
/// (`vectors/tested/*.tvec.json`), played by `tests/src/tested.rs`.
fn tested(names: &str) -> String {
    names
        .split(',')
        .filter(|n| !n.is_empty())
        .map(|n| {
            let name = n.trim_end_matches(".tvec.json");
            let id: String = name
                .chars()
                .map(|c| if c.is_ascii_alphanumeric() { c } else { '_' })
                .collect();
            format!("#[test]\nfn {id}() {{\n    play(\"{name}\");\n}}\n")
        })
        .collect()
}

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    // The shared vectors, those the stress driver found, this package's
    // own, and traces the stress driver exported for a replay (the folder
    // is there only when a replay is being made).
    let sets = [
        ("vectors", "vector_"),
        ("vectors/found", "vector_"),
        ("tests/vectors-b", "vector_b_"),
        ("tests/vectors-stress", "stress_"),
    ];
    let text: String = sets
        .iter()
        .map(|(folder, prefix)| tests(folder, prefix, &names(&format!("../{folder}"), ".vec.json")))
        .collect();
    let dir = std::env::var("OUT_DIR").unwrap();
    let dir = std::path::Path::new(&dir);
    std::fs::write(dir.join("vector_tests.rs"), text).unwrap();
    std::fs::write(
        dir.join("tested_tests.rs"),
        tested(&names("../vectors/tested", ".tvec.json")),
    )
    .unwrap();
    // The page's query files, by name, for the join (`tests/src/join/fold.rs`).
    let files: Vec<String> = names("../ui/src/queries", ".graphql")
        .split(',')
        .filter(|n| !n.is_empty())
        .map(|n| format!("{:?}", n.trim_end_matches(".graphql")))
        .collect();
    std::fs::write(
        dir.join("page_queries.rs"),
        format!(
            "const PAGE_QUERY_FILES: [&str; {}] = [{}];\n",
            files.len(),
            files.join(", ")
        ),
    )
    .unwrap();
    let shared = stage2(&names("../vectors/stage2", ".vec.json"), "stage2_", "play");
    let own = stage2(
        &names("../tests/vectors-2", ".vec.json"),
        "own2_",
        "play_own",
    );
    std::fs::write(dir.join("stage2_tests.rs"), shared + &own).unwrap();
}
