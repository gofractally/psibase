//! What the reader makes of a description: of the real ones in the tree,
//! which are read where they lie, beside the files they describe, and of
//! bad ones, each written into a folder of its own under the build's
//! scratch folder and removed when its test ends.

use app_build::{read, App, Language, Origin, Role};
use std::fs;
use std::path::{Path, PathBuf};

fn tree() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

/// A real project of the tree, by its description.
fn real(project: &str) -> App {
    read(&tree().join(project)).unwrap_or_else(|fault| panic!("{project}/{fault}"))
}

fn text_of(file: &str) -> String {
    fs::read_to_string(tree().join(file)).unwrap_or_else(|e| panic!("{file}: {e}"))
}

fn rust(package: &str) -> Language {
    Language::Rust {
        package: package.to_string(),
    }
}

fn cpp(sources: &[&str]) -> Language {
    Language::Cpp {
        sources: sources.iter().map(|s| s.to_string()).collect(),
    }
}

fn needs(app: &App) -> Vec<(&str, bool)> {
    app.dependencies
        .iter()
        .map(|d| (d.account.as_str(), d.by_build))
        .collect()
}

// ---- the real descriptions ------------------------------------------------

mod real_projects {
    use super::*;

    /// THE CHECK OF THE WHOLE FORM: what the build writes for the tutorial
    /// app is, byte for byte, the `psibase.json` a person wrote for it:
    /// the code map, the policy, the three reasons the build adds and the
    /// two the description names, in that order and layout.
    #[test]
    fn todo_gets_the_manifest_that_was_written_by_hand() {
        let app = real("examples/todo");
        assert_eq!(
            app_build::manifest(&app),
            text_of("examples/todo/psibase.json")
        );
    }

    #[test]
    fn todo_has_every_part_in_its_usual_place() {
        let app = real("examples/todo");
        let parts: Vec<(Role, &str, &Language)> = app
            .units
            .iter()
            .map(|u| (u.role, u.source.as_str(), &u.language))
            .collect();
        assert_eq!(
            parts,
            vec![
                (Role::Service, "service", &rust("todo-service")),
                (Role::Query, "query", &rust("todo-query")),
                (Role::Plugin, "client-plugin", &rust("todo-client-plugin")),
                (Role::Cli, "cli", &rust("todo-cli")),
            ]
        );
        // THE CODE FILES ARE NAMED FOR THE PROJECT, then their kind. The
        // project's name is the account's, since the description says no
        // other.
        assert_eq!(
            app.code(),
            [
                ("server/todo.wasm".to_string(), String::new()),
                ("server/todo-query.wasm".to_string(), "+1".to_string())
            ]
        );
        // The pages are a folder taken as it is, and beside it a script
        // bundled from one file, which is the toolkit's work.
        let pages = app.pages.as_ref().unwrap();
        assert_eq!(
            (pages.source.as_deref(), pages.entry.as_deref()),
            (Some("site"), Some("ui/src/todo.ts"))
        );
        assert_eq!(
            app.carried,
            ["profile.json", "terms-of-service.md", "appstore"]
        );
        assert_eq!(
            needs(&app),
            [
                ("http", true),
                ("ipfs", true),
                ("setcode", true),
                ("transact", false),
                ("accounts", false)
            ]
        );
    }

    /// THE EXAMPLE OF THE FORM HAS ITS PAGES IN TWO PLACES. `site/` holds
    /// what is carried as it is, the shell among it; `ui/` holds what the
    /// script is bundled from, and none of that lies in the folder that
    /// is carried. The shell is where a build looks for it (`index.html`
    /// of `source`), and the one script it names is the entry, by its
    /// path from the app's folder: a build that bundles writes the
    /// bundle's name in that place.
    #[test]
    fn todo_has_its_shell_where_a_build_looks_for_it() {
        let app = real("examples/todo");
        let pages = app.pages.as_ref().unwrap();
        let entry = pages.entry.as_deref().unwrap();
        let shell = pages.shell().unwrap();
        assert_eq!(shell, "site/index.html");
        let html = text_of(&format!("examples/todo/{shell}"));
        let scripts: Vec<&str> = html
            .split("<script")
            .skip(1)
            .filter_map(|tag| tag.split("src=\"").nth(1)?.split('"').next())
            .collect();
        assert_eq!(scripts, [format!("/{entry}")]);
        for (file, there) in [
            ("site/index.html", true),
            ("site/style.css", true),
            ("ui/src/todo.ts", true),
            ("site/src/todo.ts", false),
            ("site/package.json", false),
        ] {
            assert_eq!(
                tree().join("examples/todo").join(file).is_file(),
                there,
                "examples/todo/{file}"
            );
        }
    }

    #[test]
    fn the_plan_says_each_part_its_source_and_its_file() {
        let plan = app_build::plan(&real("examples/todo"));
        for line in [
            "app       the account todo\n",
            "service   Rust: the crate todo-service, in service/\n",
            "          becomes server/todo.wasm (the code of todo), with server/todo.schema.json beside it\n",
            "          becomes server/todo-query.wasm (the code of todo+1), with server/todo-query.schema.json beside it\n",
            "          becomes client/client-plugin.wasm.br (compressed)\n",
            "          becomes cli/cli.wasm.br (compressed)\n",
            "pages     site/, as it is, becomes site/\n          bundled from ui/src/todo.ts by the toolkit; the bundle becomes site/\n          the bundle's shell: site/index.html\n",
            "needs     accounts: the accounts that own lists\n",
        ] {
            assert!(plan.contains(line), "the plan has no line {line:?}:\n{plan}");
        }
        let manifest = text_of("examples/todo/psibase.json");
        assert!(plan.ends_with(&format!(
            "\npsibase.json, as the build writes it:\n{manifest}"
        )));
    }

    /// A Rust service that is not in its usual folder: the crate in the
    /// folder the `source` line names, by the name in its own
    /// `Cargo.toml`. No query service, so nothing is said of `http`; no
    /// pages, so the file store only keeps the folder.
    #[test]
    fn auth_any_is_the_crate_in_service_rs() {
        let app = real("packages/system/AuthAny");
        assert_eq!(app.account.as_deref(), Some("auth-any"));
        assert_eq!(app.units.len(), 1);
        let service = &app.units[0];
        assert_eq!(
            (service.role, service.source.as_str()),
            (Role::Service, "service-rs")
        );
        assert_eq!(service.language, rust("auth-any-service"));
        assert_eq!(service.own_headers, None);
        assert_eq!(
            app.code(),
            [("server/auth-any.wasm".to_string(), String::new())]
        );
        assert_eq!(needs(&app), [("ipfs", true), ("setcode", true)]);
        assert_eq!(app.dependencies[0].reason, "keeps the app's folder");
    }

    /// A Rust service with three outside crates: they are in its own
    /// `Cargo.toml`, and the description holds no library.
    #[test]
    fn brotli_svc_says_nothing_of_its_crates() {
        let app = real("packages/user/BrotliSvc");
        assert_eq!(app.units.len(), 1);
        assert_eq!(app.units[0].source, "service");
        assert_eq!(app.units[0].language, rust("brotli-svc"));
        assert_eq!(app.units[0].own_headers, None);
        assert!(app.libraries.is_empty());
        let crates = text_of("packages/user/BrotliSvc/service/Cargo.toml");
        for name in ["brotli", "base64", "anyhow"] {
            assert!(
                crates.contains(&format!("\n{name} = ")),
                "{name} is in the crate's own file"
            );
        }
    }

    /// The outside library's table names the archive today's build
    /// fetches, and its defines are that build's: both are held to the
    /// lines of the top `CMakeLists.txt` that fetch and build it. The
    /// archive is of one chunk, so its handle is the hash that build
    /// pins, written as the file store writes a handle.
    #[test]
    fn verify_br1_pins_bearssl_as_todays_build_does() {
        let app = real("packages/system/VerifyBr1");
        let service = &app.units[0];
        assert_eq!(service.language, cpp(&["src/VerifyBr1.cpp"]));
        assert_eq!(service.uses, ["bearssl"]);
        assert_eq!(service.stack_size, Some(32768));
        assert_eq!(app.libraries.len(), 1);
        let library = &app.libraries[0];
        assert_eq!(
            (library.name.as_str(), &library.used_by),
            ("bearssl", &vec![Role::Service])
        );
        let Origin::Outside {
            handle,
            locations,
            include,
            include_as,
            sources,
            defines,
        } = &library.origin
        else {
            panic!("bearssl is an outside library");
        };
        let today = text_of("CMakeLists.txt");
        let commit = "7bea48e5e850ab4cafbe68d3765cdaba13a86d6f";
        let sha256 = "8f02ff853b88477a760df9c963a3feea8fa057328f50ebdb94a7be6886b862cd";
        assert!(today.contains(&format!("set(WASM_BEARSSL_COMMIT {commit})")));
        assert!(today.contains(&format!("set(WASM_BEARSSL_SHA256 {sha256})")));
        assert!(today.contains(
            "https://github.com/gofractally/BearSSL/archive/${WASM_BEARSSL_COMMIT}.tar.gz"
        ));
        assert_eq!(
            *locations,
            [format!(
                "https://github.com/gofractally/BearSSL/archive/{commit}.tar.gz"
            )]
        );
        let digest = ipfs_core::digest_of_hex(sha256).unwrap();
        assert_eq!(*handle, ipfs_core::Cid::raw(digest).to_string());
        let flags: Vec<String> = defines.iter().map(|d| format!("-D{d}")).collect();
        assert!(
            today.contains(&flags.join(" ")),
            "today's build passes {flags:?}"
        );
        assert_eq!(defines.len(), 5);
        // Its headers are in inc/ and the service asks for <bearssl/...>.
        assert_eq!(
            (include.as_str(), include_as.as_deref()),
            ("inc", Some("bearssl"))
        );
        assert!(text_of("packages/system/VerifyBr1/src/VerifyBr1.cpp")
            .contains("#include <bearssl/bearssl_ec.h>"));
        assert_eq!(*sources, None);
        // The stack is the one today's link line gives it.
        assert!(
            text_of("packages/system/VerifyBr1/CMakeLists.txt").contains("-Wl,-z,stack-size=32768")
        );
    }

    /// verify-k1 is described in C++: its folder's `src/`, with
    /// libsecp256k1 as an outside library. The library's table is held
    /// to the lines of the top `CMakeLists.txt` that fetch and build it
    /// today: the same library at the same release, and for each option
    /// that build gives the library's own build, the defines that build
    /// makes of it. The table names the archive that build fetches, the
    /// archive of the tag, at the same address; the archive is of more
    /// than one chunk, so its handle is not the hash that build pins,
    /// and stands here as it was taken from those bytes. The folder
    /// holds the service in Rust besides, and the description does not
    /// name that crate.
    #[test]
    fn verify_k1_in_cpp_pins_libsecp256k1_as_todays_build_does() {
        let app = real("packages/system/VerifyK1");
        assert_eq!(app.units.len(), 1);
        let service = &app.units[0];
        assert_eq!(
            (service.role, service.source.as_str()),
            (Role::Service, "src")
        );
        assert_eq!(service.language, cpp(&["src/VerifyK1.cpp"]));
        assert_eq!(service.own_headers.as_deref(), Some("include"));
        assert_eq!(service.uses, ["secp256k1"]);
        assert_eq!(app.libraries.len(), 1);
        let library = &app.libraries[0];
        assert_eq!(
            (library.name.as_str(), &library.used_by),
            ("secp256k1", &vec![Role::Service])
        );
        let Origin::Outside {
            handle,
            locations,
            include,
            include_as,
            sources,
            defines,
        } = &library.origin
        else {
            panic!("secp256k1 is an outside library");
        };
        let today = text_of("CMakeLists.txt");
        assert_eq!(
            *locations,
            ["https://github.com/bitcoin-core/secp256k1/archive/refs/tags/v0.6.0.tar.gz"]
        );
        assert!(today.contains(&format!("        {}\n", locations[0])));
        assert_eq!(
            handle,
            "bafybeig7fq4fdftliv5tukd6yucn3r4efz357bg5uwasvv5nuehhb4ag2q"
        );
        let mut made: Vec<&str> = Vec::new();
        for (option, makes) in [
            (
                "-DSECP256K1_ECMULT_WINDOW_SIZE=8",
                &["ECMULT_WINDOW_SIZE=8"][..],
            ),
            (
                "-DSECP256K1_ECMULT_GEN_KB=2",
                &["COMB_BLOCKS=2", "COMB_TEETH=5"],
            ),
            (
                "-DSECP256K1_TEST_OVERRIDE_WIDE_MULTIPLY=int128",
                &["USE_FORCE_WIDEMUL_INT128=1"],
            ),
            // The library takes its two default callbacks from the
            // module that links it: its own call fprintf, and a module
            // that links them holds floats, which a claim's code may
            // not.
            (
                "-DSECP256K1_USE_EXTERNAL_DEFAULT_CALLBACKS=ON",
                &["USE_EXTERNAL_DEFAULT_CALLBACKS=1"],
            ),
        ] {
            assert!(
                today.contains(&format!("            {option}\n")),
                "today's build gives the library's own build {option}"
            );
            made.extend(makes);
        }
        assert_eq!(*defines, made);
        // What has no define here is switched off there: no module, no
        // assembly, no Valgrind check.
        for off in [
            "ENABLE_MODULE_ECDH",
            "ENABLE_MODULE_RECOVERY",
            "ENABLE_MODULE_EXTRAKEYS",
            "ENABLE_MODULE_SCHNORRSIG",
            "ENABLE_MODULE_MUSIG",
            "ENABLE_MODULE_ELLSWIFT",
            "ASM",
            "VALGRIND",
        ] {
            assert!(
                today.contains(&format!("            -DSECP256K1_{off}=OFF\n")),
                "today's build switches {off} off"
            );
        }
        // The three files the library's own build compiles into it.
        assert_eq!(
            sources.as_deref(),
            Some(
                &[
                    "src/secp256k1.c".to_string(),
                    "src/precomputed_ecmult.c".to_string(),
                    "src/precomputed_ecmult_gen.c".to_string()
                ][..]
            )
        );
        // Its header is in include/ and the service asks for it by its
        // name there.
        assert_eq!((include.as_str(), include_as.as_deref()), ("include", None));
        assert!(
            text_of("packages/system/VerifyK1/src/VerifyK1.cpp").contains("#include <secp256k1.h>")
        );
        // The stack is the one today's link line gives it.
        assert_eq!(service.stack_size, Some(32768));
        assert!(
            text_of("packages/system/VerifyK1/CMakeLists.txt").contains("-Wl,-z,stack-size=32768")
        );
        // The same service in Rust, which the packages carry today.
        assert!(text_of("packages/system/VerifyK1/service-rs/Cargo.toml")
            .contains("name = \"verify-k1-service\""));
    }

    /// Pages and no code. The three policy lines make the site's policy
    /// the one a site with no policy file is served with, which is what
    /// this site has today: held to the node's own words.
    #[test]
    fn permissions_is_pages_alone_with_the_policy_it_has_today() {
        let app = real("packages/user/Permissions");
        assert!(app.units.is_empty());
        assert!(app.code().is_empty());
        let pages = app.pages.as_ref().unwrap();
        assert_eq!(
            (pages.entry.as_deref(), pages.source.as_deref()),
            (Some("ui/src/main.tsx"), None)
        );
        assert_eq!(needs(&app), [("ipfs", true)]);
        assert_eq!(
            app.dependencies[0].reason,
            "keeps the app's folder, and serves the site from it"
        );
        assert!(!app_build::manifest(&app).contains("\"code\""));

        let node = text_of("packages/user/Ipfs/query-service/src/site.rs");
        let words = node
            .split("pub const DEFAULT_CSP: &str = concat!(")
            .nth(1)
            .and_then(|rest| rest.split(");").next())
            .expect("the node's default policy is the constant DEFAULT_CSP");
        let default: String = words
            .lines()
            .filter_map(|line| line.trim().strip_prefix('"')?.strip_suffix("\","))
            .collect();
        assert!(
            default.starts_with("default-src 'self';") && default.ends_with("object-src 'none';")
        );
        assert_eq!(pages.policy, default);
    }

    /// A whole app: a Rust service, a C++ query service that is one file
    /// of a folder that holds more, a Rust client plugin in its usual
    /// folder, and pages whose policy is, whole, the text of the policy
    /// file the package has.
    #[test]
    fn auth_delegate_is_a_whole_app() {
        let app = real("packages/system/AuthDelegate");
        let parts: Vec<(Role, &str, &Language)> = app
            .units
            .iter()
            .map(|u| (u.role, u.source.as_str(), &u.language))
            .collect();
        assert_eq!(
            parts,
            vec![
                (Role::Service, "service-rs", &rust("auth-delg-service")),
                (
                    Role::Query,
                    "src/RAuthDelegate.cpp",
                    &cpp(&["src/RAuthDelegate.cpp"])
                ),
                (
                    Role::Plugin,
                    "client-plugin",
                    &rust("auth-delg-client-plugin")
                ),
            ]
        );
        assert_eq!(
            app.code(),
            [
                ("server/auth-delg.wasm".to_string(), String::new()),
                ("server/auth-delg-query.wasm".to_string(), "+1".to_string())
            ]
        );
        let pages = app.pages.as_ref().unwrap();
        assert_eq!(pages.entry.as_deref(), Some("ui/src/main.ts"));
        assert_eq!(
            pages.policy,
            text_of("packages/system/AuthDelegate/site-settings/_csp").trim()
        );
        assert_eq!(
            needs(&app),
            [("http", true), ("ipfs", true), ("setcode", true)]
        );
    }

    /// The descriptions that name an entry and have NO SHELL where a build
    /// looks for it, each with the page it has in its place. They write no
    /// `source`, so the shell is `index.html` of the app's own folder, and
    /// no such file is there: their pages are built by the tree's own page
    /// build, which needs its page at `ui/index.html`, naming the script
    /// as that build serves it. The reader takes them, and a build that
    /// bundles has no page to put the bundle into. A name leaves this list
    /// when its pages are laid out as the example's are, and the test
    /// below says so: it fails for a name that is here with its shell in
    /// place.
    const NO_SHELL_YET: [(&str, &str); 2] = [
        ("packages/system/AuthDelegate", "ui/index.html"),
        ("packages/user/Permissions", "ui/index.html"),
    ];

    /// EVERY DESCRIPTION OF THE TREE, where the tree keeps its apps: each
    /// folder of `examples/`, `packages/system/` and `packages/user/`
    /// that holds an `app.toml`. Each is read. One that names an entry
    /// has its shell where a build looks for it, or is on the list above
    /// by name; none is passed over without being named there.
    #[test]
    fn every_description_with_an_entry_has_its_shell_or_is_named() {
        let mut found = Vec::new();
        for place in ["examples", "packages/system", "packages/user"] {
            let folders =
                fs::read_dir(tree().join(place)).unwrap_or_else(|e| panic!("{place}: {e}"));
            for folder in folders.flatten() {
                if folder.path().join("app.toml").is_file() {
                    let name = folder.file_name().to_string_lossy().into_owned();
                    found.push(format!("{place}/{name}"));
                }
            }
        }
        found.sort();
        assert!(
            found.iter().any(|project| project == "examples/todo"),
            "the example is not among the descriptions found: {found:?}"
        );

        let mut without_shell = Vec::new();
        for project in &found {
            let app = real(project);
            let Some(pages) = &app.pages else { continue };
            let (Some(entry), Some(shell)) = (pages.entry.as_deref(), pages.shell()) else {
                continue;
            };
            let there = tree().join(project).join(&shell).is_file();
            let named = NO_SHELL_YET.iter().find(|(name, _)| name == project);
            match (there, named) {
                (true, None) => {}
                (true, Some(_)) => panic!(
                    "{project} has its shell now ({shell}): take it off the list of those that \
                     have none"
                ),
                (false, None) => panic!(
                    "{project} names the entry {entry}, and the page a build puts the bundle \
                     into ({shell}) is not a file: lay its pages out as examples/todo's are, or \
                     name it in the list of those that have no shell, with the page it has"
                ),
                (false, Some((_, has))) => {
                    assert_eq!(pages.source, None, "{project}");
                    assert_eq!(shell, "index.html", "{project}");
                    assert!(tree().join(project).join(has).is_file(), "{project}/{has}");
                    // What the reader says of it: a plan, with the shell
                    // a build is to find.
                    let plan = app_build::plan(&app);
                    let lines = format!(
                        "pages     bundled from {entry} by the toolkit; the bundle becomes site/\n          \
                         the bundle's shell: index.html\n"
                    );
                    assert!(plan.contains(&lines), "{project}: {plan}");
                    without_shell.push(project.as_str());
                }
            }
        }
        // A name of the list that the walk did not come to, or that names
        // no entry any more, is not left standing in it.
        let named: Vec<&str> = NO_SHELL_YET.iter().map(|(name, _)| *name).collect();
        assert_eq!(without_shell, named);
    }
}

// ---- descriptions made for a test -------------------------------------------

/// A project made for one test, under the build's scratch folder.
struct Project(PathBuf);

impl Project {
    /// `files`: path in the project, and text. `app.toml` is one of them.
    fn new(name: &str, files: &[(&str, &str)]) -> Project {
        let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("app-toml-{name}"));
        if dir.exists() {
            fs::remove_dir_all(&dir).unwrap();
        }
        for (path, text) in files {
            let path = dir.join(path);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, text).unwrap();
        }
        Project(dir)
    }
}

impl Drop for Project {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

const CRATE: (&str, &str) = ("service/Cargo.toml", "[package]\nname = \"x-service\"\n");
const CPP: (&str, &str) = ("service/x.cpp", "");

/// What the reader says of a description it refuses.
fn refused(name: &str, description: &str, files: &[(&str, &str)]) -> String {
    let mut all = vec![("app.toml", description)];
    all.extend_from_slice(files);
    let project = Project::new(name, &all);
    match read(&project.0) {
        Ok(app) => panic!("read without a fault:\n{}", app_build::plan(&app)),
        Err(fault) => fault.to_string(),
    }
}

fn taken(name: &str, description: &str, files: &[(&str, &str)]) -> App {
    let mut all = vec![("app.toml", description)];
    all.extend_from_slice(files);
    let project = Project::new(name, &all);
    read(&project.0).unwrap_or_else(|fault| panic!("{fault}"))
}

mod refused_descriptions {
    use super::*;

    #[test]
    fn a_part_whose_place_does_not_exist() {
        assert_eq!(
            refused("missing-named", "account = \"x\"\n\n[service]\nsource = \"svc\"\n", &[CRATE]),
            "app.toml line 4: [service] names `svc`, which does not exist. The usual place is `service/`"
        );
        assert_eq!(
            refused("missing-usual", "account = \"x\"\n[service]\n[query]\n", &[CRATE]),
            "app.toml line 3: [query] has no `source`, and its usual place `query/` does not exist. Make the folder, name another with source = \"...\", or take [query] out"
        );
    }

    #[test]
    fn a_table_that_is_not_known() {
        assert_eq!(
            refused("unknown-table", "account = \"x\"\n[service]\n[sevice]\n", &[CRATE]),
            "app.toml line 3: `sevice` is not something an app.toml says. What it can say: account, name, [service], [query], [index.N], [validate], [nodelocal], [plugin], [cli], [pages], [module.NAME], [lib.NAME], [dependencies], [[install]]"
        );
    }

    #[test]
    fn a_key_of_a_part_that_is_not_known() {
        assert_eq!(
            refused("unknown-key", "account = \"x\"\n[service]\nfolder = \"service\"\n", &[CRATE]),
            "app.toml line 3: [service] has no key `folder`. A part's keys are: source, uses, stack-size"
        );
    }

    #[test]
    fn a_key_of_the_pages_that_is_not_known() {
        assert_eq!(
            refused("unknown-pages-key", "[pages]\nbundler = \"vite\"\n", &[("site/index.html", "")]),
            "app.toml line 2: [pages] has no key `bundler`. Its keys are: entry, source, single-page, and the tables [pages.policy] and [pages.scripts]"
        );
    }

    #[test]
    fn a_key_of_a_library_that_is_not_known() {
        let description = format!(
            "account = \"x\"\n[service]\nuses = [\"z\"]\n[lib.z]\n{HANDLE}link = \"-lz\"\n"
        );
        assert_eq!(
            refused("unknown-lib-key", &description, &[CPP]),
            "app.toml line 6: [lib.z] has no key `link`. A library's keys are: handle, locations, and where it departs from the usual layout include, include-as, sources, defines"
        );
    }

    #[test]
    fn two_parts_of_one_kind() {
        assert_eq!(
            refused("twice", "account = \"x\"\n[service]\n[query]\n[service]\nsource = \"other\"\n", &[CRATE]),
            "app.toml line 4: `service` is written twice: an app has one of each part, and a table has each key once. Put everything of it in one place"
        );
        assert_eq!(
            refused("key-twice", "account = \"x\"\n[service]\nsource = \"service\"\nsource = \"other\"\n", &[CRATE]),
            "app.toml line 4: `source` is written twice: an app has one of each part, and a table has each key once. Put everything of it in one place"
        );
    }

    #[test]
    fn two_parts_built_from_one_source() {
        // C++: the folder of one part holds the file of the other.
        assert_eq!(
            refused(
                "shared-file",
                "account = \"x\"\n[service]\nsource = \"src\"\n[query]\nsource = \"src/q.cpp\"\n",
                &[("src/s.cpp", ""), ("src/q.cpp", "")]
            ),
            "app.toml line 4: [query] would build `src/q.cpp`, which [service] builds too. Name one .cpp file for each part, or give each a folder of its own"
        );
        // Rust: one crate named by two parts.
        assert_eq!(
            refused("shared-crate", "account = \"x\"\n[service]\n[query]\nsource = \"service\"\n", &[CRATE]),
            "app.toml line 3: [query] names `service`, which is [service] already: one crate is one part"
        );
    }

    #[test]
    fn a_library_with_no_folder_and_no_table() {
        assert_eq!(
            refused("no-library", "account = \"x\"\n[service]\nuses = [\"tally\"]\n", &[CPP]),
            "app.toml line 3: [service] uses `tally`, and there is no folder `libraries/tally/` and no table [lib.tally]. A library of your own goes in that folder; an outside one gets the table, with the handle of its archive"
        );
    }

    /// The line that names an outside library's archive, and a table's
    /// two lines: the handle, and where the bytes are to be had.
    const HANDLE: &str =
        "handle = \"bafkreiepal7yko4ii55hmdpzzfr2h7xkr6qfomupkdv5xffhxzuinodczu\"\n";
    const PIN: &str = "handle = \"bafkreiepal7yko4ii55hmdpzzfr2h7xkr6qfomupkdv5xffhxzuinodczu\"\nlocations = [\"https://example.org/z/archive/0123.tar.gz\"]\n";

    #[test]
    fn a_library_that_is_a_folder_and_a_table() {
        let description = format!("account = \"x\"\n[service]\nuses = [\"z\"]\n[lib.z]\n{PIN}");
        assert_eq!(
            refused("both", &description, &[CPP, ("libraries/z/src/z.c", "")]),
            "app.toml line 4: `z` is both a folder (libraries/z/) and a table [lib.z]: a library is one or the other"
        );
    }

    #[test]
    fn a_library_table_without_its_handle() {
        let locations = PIN.lines().nth(1).unwrap();
        let description =
            format!("account = \"x\"\n[service]\nuses = [\"z\"]\n[lib.z]\n{locations}\n");
        assert_eq!(
            refused("no-handle", &description, &[CPP]),
            "app.toml line 4: [lib.z] has no `handle`. An outside library is named by the handle of its archive in the file store (handle = \"bafy...\"); where the archive's bytes are to be had is said beside it (locations)"
        );
    }

    /// A handle is one the file store gives, whole; and the keys that
    /// named a repository's commit and the hash of its archive, which
    /// left the form, are each refused by name.
    #[test]
    fn a_handle_that_is_not_one_and_the_keys_that_named_a_commit() {
        let branch = PIN.replace(
            "bafkreiepal7yko4ii55hmdpzzfr2h7xkr6qfomupkdv5xffhxzuinodczu",
            "main",
        );
        assert_eq!(
            refused("branch", &format!("account = \"x\"\n[service]\nuses = [\"z\"]\n[lib.z]\n{branch}"), &[CPP]),
            "app.toml line 5: [lib.z] handle is a handle of the file store, as `psibase files id` prints one: 59 characters that begin with bafkrei or bafybei; `main` is not one"
        );
        // the right length, and not in small letters
        let capitals = PIN.replace(
            "bafkreiepal7yko4ii55hmdpzzfr2h7xkr6qfomupkdv5xffhxzuinodczu",
            "BAFKREIEPAL7YKO4II55HMDPZZFR2H7XKR6QFOMUPKDV5XFFHXZUINODCZU",
        );
        assert_eq!(
            refused("capitals", &format!("account = \"x\"\n[service]\nuses = [\"z\"]\n[lib.z]\n{capitals}"), &[CPP]),
            "app.toml line 5: [lib.z] handle is a handle of the file store, as `psibase files id` prints one: 59 characters that begin with bafkrei or bafybei; `BAFKREIEPAL7YKO4II55HMDPZZFR2H7XKR6QFOMUPKDV5XFFHXZUINODCZU` is not one"
        );
        let instead = "Write the handle of the library's archive, as `psibase files id` prints it (handle = \"bafy...\"), and where the archive's bytes are to be had (locations = [\"https://...\"])";
        for (key, value, why) in [
            ("git", "https://example.org/z", "a library is named by the handle of its archive, and where the bytes are kept is a location"),
            ("commit", "0123456789abcdef0123456789abcdef01234567", "the handle names the archive's bytes, whichever commit they are of"),
            ("sha256", "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef", "the handle holds the archive to its bytes, as the hash did"),
        ] {
            assert_eq!(
                refused(&format!("left-{key}"), &format!("account = \"x\"\n[service]\nuses = [\"z\"]\n[lib.z]\n{PIN}{key} = \"{value}\"\n"), &[CPP]),
                format!("app.toml line 7: [lib.z] has the key `{key}`, which is no longer one: {why}. {instead}")
            );
        }
    }

    #[test]
    fn a_library_table_no_part_uses() {
        assert_eq!(
            refused("unused", &format!("account = \"x\"\n[service]\n[lib.z]\n{PIN}"), &[CPP]),
            "app.toml line 3: no part uses [lib.z]: write \"z\" in a part's `uses`, or take the table out"
        );
    }

    #[test]
    fn a_library_named_by_a_path() {
        assert_eq!(
            refused("library-path", "account = \"x\"\n[service]\nuses = [\"../z\"]\n", &[CPP]),
            "app.toml line 3: [service] uses `../z`: a library is named by one word, the name of its folder in libraries/ or of its table [lib.NAME]"
        );
    }

    #[test]
    fn a_rust_part_that_names_libraries() {
        assert_eq!(
            refused("rust-uses", "account = \"x\"\n[service]\nuses = [\"z\"]\n", &[CRATE]),
            "app.toml line 3: [service] is a Rust crate (service/Cargo.toml), so `uses` is not written here: its libraries are the crates in its Cargo.toml"
        );
    }

    #[test]
    fn a_rust_part_that_says_its_stack_here() {
        assert_eq!(
            refused("rust-stack", "account = \"x\"\n[service]\nstack-size = 32768\n", &[CRATE]),
            "app.toml line 3: [service] is a Rust crate, so `stack-size` is not written here: it is said once, in service/Cargo.toml, under [package.metadata.psibase]"
        );
    }

    #[test]
    fn a_part_that_lists_its_sources() {
        for (name, files) in [("rust-sources", [CRATE]), ("cpp-sources", [CPP])] {
            assert_eq!(
                refused(name, "account = \"x\"\n[service]\nsources = [\"x.cpp\"]\n", &files),
                "app.toml line 3: [service] cannot list `sources`: every .cpp file in a part's place is built, and a Rust crate's sources are Cargo's to find. Take the line out; `source` names the place"
            );
        }
    }

    #[test]
    fn a_stack_that_is_not_a_number_of_bytes() {
        assert_eq!(
            refused(
                "stack-text",
                "account = \"x\"\n[service]\nstack-size = \"big\"\n",
                &[CPP]
            ),
            "app.toml line 3: [service] stack-size is a number of bytes: stack-size = 32768"
        );
    }

    #[test]
    fn a_list_written_as_one_text() {
        assert_eq!(
            refused(
                "uses-text",
                "account = \"x\"\n[service]\nuses = \"z\"\n",
                &[CPP]
            ),
            "app.toml line 3: [service] uses is a list of texts in quotes: [\"one\", \"two\"]"
        );
    }

    #[test]
    fn a_place_outside_the_project() {
        for (name, place) in [
            ("outside-up", "../other/service"),
            ("outside-root", "/usr/src"),
        ] {
            assert_eq!(
                refused(name, &format!("account = \"x\"\n[service]\nsource = \"{place}\"\n"), &[CRATE]),
                format!("app.toml line 3: [service] source is a place inside the app's own folder, written from that folder; `{place}` is not")
            );
        }
    }

    #[test]
    fn a_place_that_holds_no_part() {
        assert_eq!(
            refused("no-part-there", "account = \"x\"\n[service]\n", &[("service/notes.md", "")]),
            "app.toml line 2: [service] is `service/`, which holds neither a Cargo.toml (a Rust crate) nor a .cpp file (C++)"
        );
        assert_eq!(
            refused("not-cpp", "account = \"x\"\n[service]\nsource = \"service/x.rs\"\n", &[("service/x.rs", "")]),
            "app.toml line 3: [service] names the file `service/x.rs`: a part is a crate's folder, a folder of .cpp files, or one .cpp file"
        );
        assert_eq!(
            refused("workspace", "account = \"x\"\n[service]\n", &[("service/Cargo.toml", "[workspace]\nmembers = [\"a\"]\n")]),
            "app.toml line 2: service/Cargo.toml names no crate (it has no [package] name): a part is one crate, not a workspace of several"
        );
    }

    #[test]
    fn a_part_written_as_a_value() {
        assert_eq!(
            refused("value", "account = \"x\"\nservice = \"service\"\n", &[CRATE]),
            "app.toml line 2: `service` is a table: write [service] on a line of its own, and its keys under it"
        );
    }

    #[test]
    fn an_index_service_with_no_such_number() {
        for number in ["0", "253", "01", "first"] {
            assert_eq!(
                refused(&format!("index-{number}"), &format!("account = \"x\"\n[index.{number}]\n"), &[]),
                format!("app.toml line 2: [index.{number}] is not an index service: they are numbered from 1 to 252 ([index.1], [index.2] ...)")
            );
        }
    }

    /// The pages' own command and its output left the form: each key is
    /// refused by name, and told what is written in its place.
    #[test]
    fn the_pages_own_command_and_its_output_are_refused() {
        let instead = "Write the file the pages are bundled from (entry = \"ui/src/main.ts\"), which the toolkit bundles, or name a folder of pages that are taken as they are (source = \"...\")";
        assert_eq!(
            refused("build-alone", "[pages]\nbuild = \"npm run build\"\n", &[("site/index.html", "")]),
            format!("app.toml line 2: [pages] has the key `build`, which is no longer one: no build runs a command of the pages' own. {instead}")
        );
        assert_eq!(
            refused("output-alone", "[pages]\noutput = \"dist\"\n", &[("site/index.html", "")]),
            format!("app.toml line 2: [pages] has the key `output`, which is no longer one: there is no command of the pages' own whose output it would be. {instead}")
        );
        // (the two as they were written together: the first is told)
        assert_eq!(
            refused("build-and-output", "[pages]\nsource = \"site\"\nbuild = \"npm run build\"\noutput = \"dist\"\n", &[("site/index.html", "")]),
            format!("app.toml line 3: [pages] has the key `build`, which is no longer one: no build runs a command of the pages' own. {instead}")
        );
    }

    /// An entry and a folder of pages go together, and an entry is a
    /// file of the project.
    #[test]
    fn an_entry_beside_a_source_and_an_entry_that_is_not_there() {
        let pages = taken(
            "entry-and-source",
            "[pages]\nentry = \"ui/main.ts\"\nsource = \"site\"\n",
            &[("site/index.html", ""), ("ui/main.ts", "")],
        )
        .pages
        .unwrap();
        assert_eq!(
            (
                pages.entry.as_deref(),
                pages.source.as_deref(),
                pages.shell().as_deref()
            ),
            (Some("ui/main.ts"), Some("site"), Some("site/index.html"))
        );
        assert_eq!(
            refused("entry-missing", "[pages]\nentry = \"ui/main.ts\"\n", &[("site/index.html", "")]),
            "app.toml line 2: [pages] entry names `ui/main.ts`, which is not a file of the app: it is the file the pages are bundled from, by its path from the app's folder (entry = \"ui/src/main.ts\")"
        );
    }

    #[test]
    fn pages_that_are_not_there() {
        assert_eq!(
            refused("pages-missing", "[pages]\n", &[]),
            "app.toml line 1: [pages] has no `source`, and its usual place `site/` does not exist. Make the folder, name another with source = \"...\", or take [pages] out"
        );
        assert_eq!(
            refused("pages-named", "[pages]\nsource = \"ui\"\n", &[("site/index.html", "")]),
            "app.toml line 2: [pages] names `ui`, which is not a folder of the app. The usual place is `site/`"
        );
    }

    #[test]
    fn a_policy_line_that_holds_two_parts() {
        assert_eq!(
            refused(
                "policy-two",
                "[pages]\n[pages.policy]\nscript-src = \"'self';img-src *\"\n",
                &[("site/index.html", "")]
            ),
            "app.toml line 3: [pages.policy] script-src holds a `;` or a line break: one line here is one part of the policy"
        );
    }

    #[test]
    fn single_page_in_quotes() {
        assert_eq!(
            refused(
                "spa-text",
                "[pages]\nsingle-page = \"yes\"\n",
                &[("site/index.html", "")]
            ),
            "app.toml line 2: [pages] single-page is true or false, without quotes"
        );
    }

    /// (Not refused any more: the app's own sentence for a dependency
    /// the build writes stands in place of the build's.)
    #[test]
    fn a_dependency_the_build_writes_itself() {
        let app = taken("written-twice", "account = \"x\"\n[service]\n[dependencies]\ntokens = \"it moves tokens\"\nsetcode = \"sets the code\"\n", &[CRATE]);
        let needs: Vec<(&str, &str, bool)> = app
            .dependencies
            .iter()
            .map(|d| (d.account.as_str(), d.reason.as_str(), d.by_build))
            .collect();
        assert_eq!(
            needs,
            [
                ("ipfs", "keeps the app's folder", true),
                ("setcode", "sets the code", false),
                ("tokens", "it moves tokens", false)
            ]
        );
    }

    #[test]
    fn a_dependency_with_no_reason() {
        assert_eq!(
            refused("no-reason", "account = \"x\"\n[service]\n[dependencies]\ntokens = \"\"\n", &[CRATE]),
            "app.toml line 4: [dependencies] tokens says in words why the app needs it: tokens = \"why\""
        );
    }

    #[test]
    fn code_without_an_account() {
        assert_eq!(
            refused("no-account", "[service]\n", &[CRATE]),
            "app.toml: an app with code says which account it runs as: write account = \"...\" at the top"
        );
        assert_eq!(
            refused("account-number", "account = 7\n[service]\n", &[CRATE]),
            "app.toml line 1: `account` is the account's name in quotes: account = \"todo\""
        );
    }

    #[test]
    fn an_app_with_no_part() {
        assert_eq!(
            refused("no-part", "account = \"x\"\n", &[]),
            "app.toml: the app has no part: write at least one of [service], [query], [plugin], [cli], [pages]"
        );
    }

    #[test]
    fn a_file_that_is_not_toml() {
        let said = refused("not-toml", "account = \"x\"\n[service\n", &[CRATE]);
        assert!(
            said.starts_with("app.toml line 2: this is not TOML ("),
            "{said}"
        );
    }

    /// A table written as a text, and a text written as a number: each
    /// is told what it is to be.
    #[test]
    fn a_thing_written_as_another_kind_of_value() {
        for (name, description, files, said) in [
            (
                "index-text",
                "account = \"x\"\nindex = \"one\"\n[service]\n",
                [CRATE],
                "app.toml line 2: an index service is a table with its number: [index.1]",
            ),
            (
                "lib-text",
                "account = \"x\"\nlib = \"z\"\n[service]\n",
                [CPP],
                "app.toml line 2: an outside library is a table with its name: [lib.NAME]",
            ),
            (
                "lib-name-text",
                "account = \"x\"\n[service]\n[lib]\nz = \"https://example.org/z\"\n",
                [CPP],
                "app.toml line 4: an outside library is a table: write [lib.z] on a line of its own, and its keys under it",
            ),
            (
                "pages-text",
                "pages = \"site\"\n",
                [("site/index.html", "")],
                "app.toml line 1: `pages` is a table: write [pages] on a line of its own, and its keys under it",
            ),
            (
                "policy-text",
                "[pages]\npolicy = \"default-src 'self'\"\n",
                [("site/index.html", "")],
                "app.toml line 2: the policy is a table: write [pages.policy], and under it the parts that differ",
            ),
            (
                "dependencies-text",
                "account = \"x\"\ndependencies = \"tokens\"\n[service]\n",
                [CRATE],
                "app.toml line 2: `dependencies` is a table: write [dependencies], and under it a line for each service: account = \"why\"",
            ),
            (
                "place-number",
                "account = \"x\"\n[service]\nsource = 5\n",
                [CRATE],
                "app.toml line 3: [service] source is a place in quotes: \"src\"",
            ),
            (
                "entry-number",
                "[pages]\nentry = 5\n",
                [("site/index.html", "")],
                "app.toml line 2: [pages] entry is a place in quotes: \"src\"",
            ),
            (
                "stack-none",
                "account = \"x\"\n[service]\nstack-size = 0\n",
                [CPP],
                "app.toml line 3: [service] stack-size is a number of bytes: stack-size = 32768",
            ),
            (
                "reason-blank",
                "account = \"x\"\n[service]\n[dependencies]\ntokens = \"  \"\n",
                [CRATE],
                "app.toml line 4: [dependencies] tokens says in words why the app needs it: tokens = \"why\"",
            ),
        ] {
            assert_eq!(refused(name, description, &files), said);
        }
    }

    #[test]
    fn a_project_with_no_description() {
        let project = Project::new("no-description", &[CRATE]);
        let said = read(&project.0).unwrap_err().to_string();
        assert!(
            said.starts_with("app.toml: there is none to read in "),
            "{said}"
        );
    }

    /// The project's name is one word that can be part of a file's name.
    #[test]
    fn a_name_that_is_not_a_projects_name() {
        for (case, name) in [
            "\"\"", "\"A\"", "\"a b\"", "\"a/b\"", "\"-a\"", "\"a-\"", "\"..\"", "\"a.b\"", "7",
            "[\"a\"]",
        ]
        .iter()
        .enumerate()
        {
            assert_eq!(
                refused(
                    &format!("bad-name-{case}"),
                    &format!("account = \"x\"\nname = {name}\n[service]\n"),
                    &[CRATE]
                ),
                "app.toml line 2: `name` is the project's name in quotes: small letters, digits and hyphens, not beginning or ending with a hyphen (name = \"auth-any-cpp\")",
                "{name}"
            );
        }
    }

    /// A name names the code files: an app with no code has none to name.
    #[test]
    fn a_name_where_nothing_is_code() {
        assert_eq!(
            refused("name-no-code", "name = \"x\"\n[pages]\n", &[("site/index.html", "")]),
            "app.toml line 1: `name` names the app's code files, and this app has no code. Take the line out"
        );
    }

    /// Where no name is written the account's is the project's, and is
    /// held to what a file's name can be.
    #[test]
    fn an_account_that_cannot_name_a_file() {
        for (case, account) in ["My App", "../x", "a/b", "-a"].iter().enumerate() {
            assert_eq!(
                refused(
                    &format!("bad-account-{case}"),
                    &format!("account = \"{account}\"\n[service]\n"),
                    &[CRATE]
                ),
                format!("app.toml line 1: the app's code files are named for its account, and `{account}` cannot be part of a file's name: small letters, digits and hyphens, not beginning or ending with a hyphen")
            );
        }
    }

    /// `server/nodelocal.wasm` is the file of the part that runs on a
    /// node: no project's own code takes its place.
    #[test]
    fn a_project_named_as_the_part_that_runs_on_a_node() {
        let said = |line: usize| {
            format!("app.toml line {line}: the project cannot be named `nodelocal`: server/nodelocal.wasm is the file of the part that runs on a node. Say another name for the project: name = \"...\"")
        };
        assert_eq!(
            refused(
                "named-nodelocal-account",
                "account = \"nodelocal\"\n[service]\n",
                &[CRATE]
            ),
            said(1)
        );
        assert_eq!(
            refused(
                "named-nodelocal-name",
                "account = \"x\"\nname = \"nodelocal\"\n[service]\n",
                &[CRATE]
            ),
            said(2)
        );
    }
}

mod taken_descriptions {
    use super::*;

    /// A library kept in the project needs no table. (No project of the
    /// tree has one yet, so this one is made here.)
    #[test]
    fn a_library_of_the_project_needs_no_entry() {
        let app = taken(
            "own-library",
            "account = \"x\"\n[service]\nuses = [\"tally\"]\n[query]\nuses = [\"tally\"]\n",
            &[
                CPP,
                ("query/q.cpp", ""),
                ("libraries/tally/src/tally.cpp", ""),
            ],
        );
        assert_eq!(app.libraries.len(), 1);
        assert_eq!(app.libraries[0].name, "tally");
        assert_eq!(
            app.libraries[0].origin,
            Origin::Project {
                folder: "libraries/tally".to_string()
            }
        );
        assert_eq!(app.libraries[0].used_by, [Role::Service, Role::Query]);
    }

    /// An outside library that is laid out as usual says only its
    /// handle: its headers are in `include/`, its sources everything
    /// under `src/`, and no location is named for its archive.
    #[test]
    fn an_outside_library_laid_out_as_usual_says_only_its_handle() {
        let description = "account = \"x\"\n[service]\nuses = [\"z\"]\n[lib.z]\nhandle = \"bafybeig7fq4fdftliv5tukd6yucn3r4efz357bg5uwasvv5nuehhb4ag2q\"\n";
        let app = taken("usual-library", description, &[CPP]);
        assert_eq!(
            app.libraries[0].origin,
            Origin::Outside {
                handle: "bafybeig7fq4fdftliv5tukd6yucn3r4efz357bg5uwasvv5nuehhb4ag2q".to_string(),
                locations: Vec::new(),
                include: "include".to_string(),
                include_as: None,
                sources: None,
                defines: Vec::new(),
            }
        );
    }

    /// Every `.cpp` file of a part's folder is built, at any depth, in
    /// one order; other files and hidden names are not sources.
    #[test]
    fn a_cpp_folder_is_built_whole() {
        let app = taken(
            "cpp-folder",
            "account = \"x\"\n[service]\n",
            &[
                ("service/b.cpp", ""),
                ("service/a.cpp", ""),
                ("service/deep/er/c.cpp", ""),
                ("service/a.hpp", ""),
                ("service/notes.md", ""),
                ("service/.old/d.cpp", ""),
            ],
        );
        assert_eq!(
            app.units[0].language,
            cpp(&["service/a.cpp", "service/b.cpp", "service/deep/er/c.cpp"])
        );
        // The project has no include/ folder, so none is given.
        assert_eq!(app.units[0].own_headers, None);
    }

    /// A C++ part is given the project's own `include/` without asking,
    /// where the project has one.
    #[test]
    fn a_cpp_part_is_given_the_projects_own_headers() {
        let app = taken(
            "cpp-own-headers",
            "account = \"x\"\n[service]\n",
            &[("service/a.cpp", ""), ("include/x/a.hpp", "")],
        );
        assert_eq!(app.units[0].own_headers.as_deref(), Some("include"));
        assert!(app_build::plan(&app)
            .contains("given unasked: psibase's library and the app's own include/\n"));
    }

    /// A folder that holds a `Cargo.toml` is a crate, whatever else is in it.
    #[test]
    fn a_crate_with_cpp_in_it_is_a_crate() {
        let app = taken(
            "crate-with-cpp",
            "account = \"x\"\n[service]\n",
            &[CRATE, CPP],
        );
        assert_eq!(app.units[0].language, rust("x-service"));
    }

    /// The kinds nothing is built for yet have their names, their usual
    /// folders, their files and their accounts.
    #[test]
    fn the_other_kinds_of_part() {
        let app = taken(
            "other-kinds",
            "account = \"x\"\n[nodelocal]\n[validate]\n[index.2]\n[index.1]\n[service]\n",
            &[
                CPP,
                ("index1/i.cpp", ""),
                ("index2/i.cpp", ""),
                ("validate/v.cpp", ""),
                ("nodelocal/n.cpp", ""),
            ],
        );
        let parts: Vec<(String, &str)> = app
            .units
            .iter()
            .map(|u| (u.role.table(), u.source.as_str()))
            .collect();
        assert_eq!(
            parts,
            vec![
                ("service".to_string(), "service"),
                ("index.1".to_string(), "index1"),
                ("index.2".to_string(), "index2"),
                ("validate".to_string(), "validate"),
                ("nodelocal".to_string(), "nodelocal"),
            ]
        );
        // The node-local service is carried under its one name and is
        // nobody's code; every other is named for the project.
        assert!(app_build::plan(&app).contains(
            "          becomes server/nodelocal.wasm (runs on a node; a deploy never installs it)\n"
        ));
        let code: Vec<(String, String)> = [
            ("server/x.wasm", ""),
            ("server/x-index1.wasm", "+2"),
            ("server/x-index2.wasm", "+3"),
            ("server/x-validate.wasm", "+255"),
        ]
        .iter()
        .map(|(file, sub)| (file.to_string(), sub.to_string()))
        .collect();
        assert_eq!(app.code(), code);
    }

    /// A policy line changes the part of that name where it stands, and a
    /// part the usual policy does not have is added after the others.
    #[test]
    fn a_policy_line_changes_one_part_or_adds_one() {
        let app = taken(
            "policy",
            "[pages]\nsingle-page = true\n[pages.policy]\nworker-src = \"'self'\"\nconnect-src = \"'self' https://example.org\"\n",
            &[("site/index.html", "")],
        );
        let pages = app.pages.as_ref().unwrap();
        assert!(pages.single_page);
        assert_eq!(
            pages.policy,
            "default-src 'self';script-src 'self';style-src 'self' 'unsafe-inline';img-src 'self' data:;font-src 'self';connect-src 'self' https://example.org;frame-src supervisor.{{root}} vault.{{root}};frame-ancestors 'self' home.{{root}};base-uri 'none';form-action 'self';object-src 'none';worker-src 'self';"
        );
        // Plain files: the folder itself is the site, and an app of pages
        // alone needs no account.
        assert_eq!(
            (pages.entry.as_deref(), pages.source.as_deref()),
            (None, Some("site"))
        );
        assert_eq!(app.account, None);
        assert!(app_build::manifest(&app)
            .starts_with("{\n    \"site\": {\n        \"single-page\": true,\n"));
    }

    /// A folder may be named with the stroke after it.
    #[test]
    fn a_place_named_with_a_stroke_after_it() {
        let app = taken(
            "stroke",
            "account = \"x\"\n[service]\nsource = \"svc/\"\n",
            &[("svc/Cargo.toml", "[package]\nname = \"x-service\"\n")],
        );
        assert_eq!(app.units[0].source, "svc");
        assert_eq!(app.units[0].language, rust("x-service"));
    }

    /// A reason is written into the manifest as a text, whatever is in it.
    #[test]
    fn a_reason_with_quotes_in_it() {
        let app = taken(
            "quotes",
            "account = \"x\"\n[service]\n[dependencies]\ntokens = 'moves \"x\" tokens\\now'\n",
            &[CRATE],
        );
        assert!(
            app_build::manifest(&app).contains("\"reason\": \"moves \\\"x\\\" tokens\\\\now\"\n")
        );
    }

    /// Every account's name can be part of a file's name, one that begins
    /// with a digit too.
    #[test]
    fn an_account_that_begins_with_a_digit() {
        let app = taken("digit-first", "account = \"4you\"\n[service]\n", &[CRATE]);
        assert_eq!(
            app.code(),
            [("server/4you.wasm".to_string(), String::new())]
        );
    }

    /// A project names its code files after itself. Its name is the
    /// account's unless it says another, which a second implementation of
    /// one account's service does: the two projects' files then differ in
    /// name as they do in bytes. The account is said by `psibase.json`,
    /// which names each file with the account it is the code of.
    #[test]
    fn a_project_with_a_name_of_its_own() {
        let app = taken(
            "own-name",
            "account = \"auth-any\"\nname = \"auth-any-cpp\"\n[service]\n[query]\n",
            &[CPP, ("query/q.cpp", "")],
        );
        assert_eq!(app.account.as_deref(), Some("auth-any"));
        assert_eq!(
            app.code(),
            [
                ("server/auth-any-cpp.wasm".to_string(), String::new()),
                (
                    "server/auth-any-cpp-query.wasm".to_string(),
                    "+1".to_string()
                )
            ]
        );
        let plan = app_build::plan(&app);
        for line in [
            "app       the account auth-any; the project is named auth-any-cpp\n",
            "          becomes server/auth-any-cpp.wasm (the code of auth-any), with server/auth-any-cpp.schema.json beside it\n",
            "          becomes server/auth-any-cpp-query.wasm (the code of auth-any+1), with server/auth-any-cpp-query.schema.json beside it\n",
        ] {
            assert!(plan.contains(line), "the plan has no line {line:?}:\n{plan}");
        }
        assert!(app_build::manifest(&app).starts_with(
            "{\n    \"account\": \"auth-any\",\n    \"code\": {\n        \"server/auth-any-cpp.wasm\": \"\",\n        \"server/auth-any-cpp-query.wasm\": \"+1\"\n    },\n"
        ));
    }
}
