//! What the build step runs, where, and what it does with the result.
//!
//! No compiler is run by these tests. Where a test needs the builder to
//! have run, a small script stands in for `cargo-psibase`: it writes down
//! the folder it was run in and what it was told, and leaves a module
//! where the real one would.

#![cfg(unix)]

use app_build::{build, read, steps, Role};
use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

fn tree() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn text_of(file: &str) -> String {
    fs::read_to_string(tree().join(file)).unwrap_or_else(|e| panic!("{file}: {e}"))
}

// ---- the real descriptions ------------------------------------------------

/// The Rust service of auth-any is built in its crate's own folder, by
/// the crate's name, into the target folder given. The service's stack
/// is said in the crate's own manifest, which cargo-psibase reads: the
/// description does not repeat it, and the line is held to here.
#[test]
fn auth_any_is_built_in_its_crates_own_folder() {
    let project = tree().join("packages/system/AuthAny");
    let app = read(&project).unwrap();
    let all = steps(
        &project,
        &app,
        Path::new("/t"),
        Path::new("/b/cargo-psibase"),
    )
    .unwrap();
    assert_eq!(all.len(), 1);
    let step = &all[0];
    assert_eq!(step.role, Role::Service);
    assert_eq!(step.folder, project.join("service-rs"));
    assert_eq!(step.program, Path::new("/b/cargo-psibase"));
    assert_eq!(
        step.args,
        ["build", "-p", "auth-any-service", "--target-dir", "/t"]
    );
    assert_eq!(
        step.module,
        Path::new("/t/wasm32-wasip1/release/auth-any-service.wasm")
    );
    assert_eq!(
        step.schema,
        Path::new("/t/wasm32-wasip1/release/auth-any-service.schema.json")
    );
    let manifest = text_of("packages/system/AuthAny/service-rs/Cargo.toml");
    assert!(
        manifest.contains("[package.metadata.psibase]\n")
            && manifest.contains("\nstack-size = 16384\n"),
        "the crate's manifest says its stack"
    );
}

#[test]
fn brotli_svc_is_built_in_its_usual_folder() {
    let project = tree().join("packages/user/BrotliSvc");
    let app = read(&project).unwrap();
    let all = steps(&project, &app, Path::new("/t"), Path::new("/b")).unwrap();
    assert_eq!(all.len(), 1);
    assert_eq!(all[0].folder, project.join("service"));
    assert_eq!(all[0].args[..3], ["build", "-p", "brotli-svc"]);
}

/// The builder is run in another folder than this program was started
/// in, so a path that was given from here is made whole before it is
/// handed on.
#[test]
fn a_path_given_from_here_is_made_whole() {
    let app = read(&tree().join("packages/system/AuthAny")).unwrap();
    let here = std::env::current_dir().unwrap();
    let all = steps(
        Path::new("some/project"),
        &app,
        Path::new("some/target"),
        Path::new("bin/cargo-psibase"),
    )
    .unwrap();
    assert_eq!(all[0].folder, here.join("some/project/service-rs"));
    assert_eq!(all[0].program, here.join("bin/cargo-psibase"));
    assert_eq!(
        all[0].args[4],
        here.join("some/target").display().to_string()
    );
    assert!(all[0].module.starts_with(here.join("some/target")));
}

/// Parts this command does not compile yet are named, all of them, and
/// the app is refused whole.
#[test]
fn an_app_with_a_part_that_is_not_compiled_yet() {
    let refused = |project: &str| {
        let project = tree().join(project);
        let app = read(&project).unwrap();
        steps(&project, &app, Path::new("/t"), Path::new("/b")).unwrap_err()
    };
    assert_eq!(
        refused("examples/todo"),
        "this command compiles Rust services only so far, and the app has [plugin], [cli] \
         besides. Nothing was run"
    );
    // C++
    assert_eq!(
        refused("packages/system/VerifyBr1"),
        "this command compiles Rust services only so far, and the app has [service] besides. \
         Nothing was run"
    );
    // a Rust service beside a C++ one
    assert_eq!(
        refused("packages/system/AuthDelegate"),
        "this command compiles Rust services only so far, and the app has [query], [plugin] \
         besides. Nothing was run"
    );
    // pages alone
    assert_eq!(
        refused("packages/user/Permissions"),
        "the app has no part to compile. Nothing was run"
    );
}

// ---- with a script in the builder's place ---------------------------------

/// One at a time: a script that was just written is run.
static ONE_AT_A_TIME: Mutex<()> = Mutex::new(());

/// A project made for one test, with a script in the builder's place.
struct Project(PathBuf);

impl Project {
    /// `does`: what the script does after it has written down where it
    /// was run (`ran-in`) and with what (`ran-with`), both beside it. Its
    /// arguments are the builder's: `$3` the crate, `$5` the target.
    fn new(name: &str, files: &[(&str, &str)], does: &str) -> Project {
        let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("app-build-{name}"));
        if dir.exists() {
            fs::remove_dir_all(&dir).unwrap();
        }
        for (path, text) in files {
            let path = dir.join(path);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, text).unwrap();
        }
        let script = dir.join("builder");
        fs::write(
            &script,
            format!(
                "#!/bin/sh\nbeside=$(dirname \"$0\")\npwd -P >> \"$beside/ran-in\"\n\
                 echo \"$*\" >> \"$beside/ran-with\"\n{does}\n"
            ),
        )
        .unwrap();
        fs::set_permissions(&script, fs::Permissions::from_mode(0o755)).unwrap();
        Project(dir)
    }

    fn build(&self) -> Result<Vec<String>, String> {
        let app = read(&self.0).unwrap_or_else(|fault| panic!("{fault}"));
        build(
            &self.0,
            &app,
            &self.0.join("built"),
            &self.0.join("target"),
            &self.0.join("builder"),
        )
    }

    fn text(&self, file: &str) -> String {
        fs::read_to_string(self.0.join(file)).unwrap_or_else(|e| panic!("{file}: {e}"))
    }

    /// The folder, as the system names it (`pwd -P`).
    fn folder(&self, part: &str) -> String {
        self.0
            .join(part)
            .canonicalize()
            .unwrap()
            .display()
            .to_string()
    }
}

impl Drop for Project {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

/// As the real builder: a module and a schema named by the crate.
const LEAVES_A_MODULE: &str = "mkdir -p \"$5/wasm32-wasip1/release\"\n\
     printf 'module of %s' \"$3\" > \"$5/wasm32-wasip1/release/$3.wasm\"\n\
     printf 'schema of %s' \"$3\" > \"$5/wasm32-wasip1/release/$3.schema.json\"";

const TWO_SERVICES: &[(&str, &str)] = &[
    (
        "app.toml",
        "account = \"x\"\n[service]\n[query]\nsource = \"asks\"\n",
    ),
    ("service/Cargo.toml", "[package]\nname = \"x-service\"\n"),
    ("asks/Cargo.toml", "[package]\nname = \"x-query\"\n"),
];

/// Each service is built in its own crate's folder, in the order of the
/// parts, and its module and schema are copied under the name of its kind.
#[test]
fn each_service_is_built_in_its_own_folder_and_copied_by_its_kind() {
    let _one = ONE_AT_A_TIME
        .lock()
        .unwrap_or_else(|held| held.into_inner());
    let project = Project::new("two", TWO_SERVICES, LEAVES_A_MODULE);
    let said = project.build().unwrap();
    assert_eq!(
        project.text("ran-in"),
        format!(
            "{}\n{}\n",
            project.folder("service"),
            project.folder("asks")
        )
    );
    let target = project.0.join("target").display().to_string();
    assert_eq!(
        project.text("ran-with"),
        format!(
            "build -p x-service --target-dir {target}\nbuild -p x-query --target-dir {target}\n"
        )
    );
    assert_eq!(project.text("built/service.wasm"), "module of x-service");
    assert_eq!(
        project.text("built/service.schema.json"),
        "schema of x-service"
    );
    assert_eq!(project.text("built/query.wasm"), "module of x-query");
    assert_eq!(project.text("built/query.schema.json"), "schema of x-query");
    // what was run is said, with the folder it was run in
    assert_eq!(said.len(), 6);
    assert_eq!(
        said[0],
        format!(
            "[service] in {}: {} build -p x-service --target-dir {target}",
            project.0.join("service").display(),
            project.0.join("builder").display()
        )
    );
    assert!(
        said[1].ends_with("built/service.wasm  19 bytes"),
        "{}",
        said[1]
    );
}

/// A builder that fails: the app is not built, whatever the builder left.
#[test]
fn a_builder_that_fails() {
    let _one = ONE_AT_A_TIME
        .lock()
        .unwrap_or_else(|held| held.into_inner());
    let project = Project::new("fails", TWO_SERVICES, &format!("{LEAVES_A_MODULE}\nexit 3"));
    let why = project.build().unwrap_err();
    assert!(why.starts_with("[service] was not built: `"), "{why}");
    assert!(
        why.ends_with("ended with exit status: 3. What it said is above"),
        "{why}"
    );
    assert!(!project.0.join("built/service.wasm").exists());
    // and the next part was not started
    assert_eq!(
        project.text("ran-in"),
        format!("{}\n", project.folder("service"))
    );
}

/// A builder that ends well and leaves no module where one belongs.
#[test]
fn a_builder_that_leaves_no_module() {
    let _one = ONE_AT_A_TIME
        .lock()
        .unwrap_or_else(|held| held.into_inner());
    let project = Project::new("nothing", TWO_SERVICES, "exit 0");
    let why = project.build().unwrap_err();
    assert!(why.starts_with("[service] was built, and "), "{why}");
    assert!(
        why.contains("/target/wasm32-wasip1/release/x-service.wasm is not there"),
        "{why}"
    );
}

/// Nothing is run for an app that has a part this command does not
/// compile: not even the parts it could.
#[test]
fn nothing_is_run_for_an_app_that_is_refused() {
    let _one = ONE_AT_A_TIME
        .lock()
        .unwrap_or_else(|held| held.into_inner());
    let project = Project::new(
        "refused",
        &[
            (
                "app.toml",
                "account = \"x\"\n[service]\n[query]\nsource = \"asks.cpp\"\n",
            ),
            ("service/Cargo.toml", "[package]\nname = \"x-service\"\n"),
            ("asks.cpp", ""),
        ],
        LEAVES_A_MODULE,
    );
    assert_eq!(
        project.build().unwrap_err(),
        "this command compiles Rust services only so far, and the app has [query] besides. \
         Nothing was run"
    );
    assert!(!project.0.join("ran-in").exists());
    assert!(!project.0.join("built").exists());
}
