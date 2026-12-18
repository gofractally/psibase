//! Lists the vector files for the tests: the tester gives a test module
//! files by name but no folder listing, so the names are fixed at build.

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

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rustc-env=EX_VECTORS_SHARED={}", names("../vectors"));
    println!("cargo:rustc-env=EX_VECTORS_B={}", names("../tests/vectors-b"));
}
