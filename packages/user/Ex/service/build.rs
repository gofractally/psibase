//! Lists the vector files for the tests: the tester gives a test module
//! files by name but no folder listing, so the names are fixed at build:
//! one generated test per vector file.

fn names(dir: &str) -> String {
    println!("cargo:rerun-if-changed={dir}");
    let mut names: Vec<String> = std::fs::read_dir(dir)
        .map(|entries| {
            entries
                .filter_map(|e| e.ok())
                .map(|e| e.file_name().to_string_lossy().to_string())
                .filter(|n| n.ends_with(".vec.json"))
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

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    // The shared vectors, those the stress driver found, this package's
    // own, and traces the stress driver exported for a replay (the folder
    // is there only when a replay is being made).
    // `vectors/stage2`: the stage 2 vectors (`config.open`), played by
    // the stage 2 driver; one that needs a part the build does not have
    // says so and is not played.
    // `tests/vectors-b/stage2`: this package's own stage 2 vectors, for
    // what no shared vector reaches; their expectations are the model's
    // (`ex-vec write`), never written by hand.
    let sets = [
        ("vectors", "vector_"),
        ("vectors/found", "vector_"),
        ("vectors/stage2", "stage2_"),
        ("tests/vectors-b", "vector_b_"),
        ("tests/vectors-b/stage2", "stage2_b_"),
        ("tests/vectors-stress", "stress_"),
    ];
    let text: String = sets
        .iter()
        .map(|(folder, prefix)| tests(folder, prefix, &names(&format!("../{folder}"))))
        .collect();
    let out = std::path::Path::new(&std::env::var("OUT_DIR").unwrap()).join("vector_tests.rs");
    std::fs::write(out, text).unwrap();
}
