//! Admission here against the C++ node's admission, module by module.
//!
//! What is compared is the whole line the C++ reference tool prints
//! (`cpp-reference/admission_reference.cpp`): accept or refuse; for a module
//! that is admitted the number of functions, a hash of the per-function stack
//! costs (what the node hands to wasmtime, which enforces the stack budget
//! with them), a hash of the per-function measure that
//! `max_branch_local_pairs` limits, and the entry points; for one that is
//! refused, the reason.
//!
//! `cargo test` needs no C++: it compares with `tests/admission-data/recorded/*.txt`,
//! which hold, for every input, the C++ verdict and a hash of the C++ line.
//!
//! The tests named `live_*` are ignored unless asked for. They run the C++
//! tool on the same inputs and compare line with line:
//!
//!   cpp-reference/build.sh
//!   PSINODE_ADMISSION_REFERENCE=$PWD/cpp-reference/build/admission-reference \
//!     cargo test --release -p psizam --test admission_differential -- --ignored live_
//!
//! With `PSINODE_ADMISSION_RECORD=1` as well they rewrite the recorded files
//! from what the C++ tool said (and fail all the same if Rust disagrees).
//! `PSINODE_ADMISSION_MODULES=dir:dir` adds every `.wasm` under those
//! directories (service modules built on this machine) to `*_machine_modules`.
//! Under `PSINODE_REQUIRE=1` (CI) `recorded_machine_modules` fails when the
//! variable names no module.

mod support;

use psizam::admission::Scope;
use std::collections::HashMap;
use std::fmt::Write as _;
use std::panic::{catch_unwind, AssertUnwindSafe};
use support::*;

/// Mutations of each module of the packed corpora and of the limit probes
/// that are small: about 15,000 seeds, more than 210,000 inputs.
const MUTATIONS_PER_SEED: u32 = 14;
/// Mutations of each module found on this machine.
const MUTATIONS_PER_MACHINE_MODULE: u32 = 48;

const BOTH: &[Scope] = &[Scope::Module, Scope::Chain];
const ALL: &[Scope] = &[Scope::Module, Scope::Chain, Scope::Local];

/// Inputs that are judged and recorded together: one module, or the
/// mutations of one seed.
struct Unit {
    id: String,
    cases: Vec<Case>,
}

fn singles(cases: Vec<Case>) -> impl Iterator<Item = Unit> {
    cases.into_iter().map(|case| Unit {
        id: case.id.clone(),
        cases: vec![case],
    })
}

fn mutations(seeds: Vec<Case>, count: u32) -> impl Iterator<Item = Unit> {
    seeds.into_iter().map(move |seed| Unit {
        cases: (0..count)
            .map(|i| Case::new(format!("{}#{i}", seed.id), mutate(&seed.bytes, i)))
            .collect(),
        id: seed.id,
    })
}

fn pack_seeds() -> Vec<Case> {
    let mut seeds = read_pack("structured.pack");
    seeds.extend(read_pack("spec.pack"));
    seeds.extend(repo_modules());
    // The probes that need no setting: mutations run under the defaults.
    seeds.extend(
        probes()
            .into_iter()
            .filter(|p| p.settings.is_empty() && p.bytes.len() < 100_000),
    );
    seeds
}

/// Both packed corpora again, with every member of the configuration at its
/// ceiling: what the default limits refuse is then mostly admitted.
fn ceiling_cases() -> Vec<Case> {
    let mut cases = read_pack("structured.pack");
    cases.extend(read_pack("spec.pack"));
    cases.extend(probes().into_iter().filter(|p| p.settings.is_empty()));
    at_ceilings(cases)
}

/// Rust's line for a case; a panic is a line of its own, so that it is
/// reported with the module that caused it.
fn judge(case: &Case, scope: Scope) -> String {
    catch_unwind(AssertUnwindSafe(|| case.judge(scope))).unwrap_or_else(|_| "PANIC".to_string())
}

fn verdict(line: &str) -> char {
    if line.starts_with("accept ") {
        'A'
    } else if line.starts_with("refuse ") {
        'R'
    } else {
        'X'
    }
}

/// What is recorded of a unit in one scope: the verdict of each input, and a
/// hash of the lines.
fn digest(scope: Scope, lines: &[String]) -> String {
    let verdicts: String = lines.iter().map(|l| verdict(l)).collect();
    format!(
        "{}{}:{:016x}",
        scope_letter(scope),
        verdicts,
        fnv(lines.join("\n").bytes())
    )
}

fn recorded_path(group: &str) -> std::path::PathBuf {
    data_dir().join("recorded").join(format!("{group}.txt"))
}

/// The first word of a unit's id is its key (a machine module's id goes on
/// with where it was found).
fn key(id: &str) -> &str {
    id.split(' ').next().unwrap_or(id)
}

#[derive(Default)]
struct Tally {
    units: usize,
    inputs: usize,
    judgments: usize,
    accepted: usize,
    unrecorded: usize,
    failures: Vec<String>,
}

impl Tally {
    fn fail(&mut self, message: String) {
        if self.failures.len() < 40 {
            self.failures.push(message);
        } else if self.failures.len() == 40 {
            self.failures.push("... and more".into());
        }
    }

    fn finish(self, group: &str, what: &str) {
        println!(
            "{group}: {} inputs ({} units), {} judgments, {} admitted, {what}{}",
            self.inputs,
            self.units,
            self.judgments,
            self.accepted,
            if self.unrecorded != 0 {
                format!(", {} units not in the recorded file", self.unrecorded)
            } else {
                String::new()
            }
        );
        assert!(
            self.failures.is_empty(),
            "{group}: {} disagreements:\n{}",
            self.failures.len(),
            self.failures.join("\n")
        );
    }
}

/// Compares Rust with the recorded C++ results. `partial`: a unit that is
/// not recorded is counted, not failed (modules of another machine).
fn check_recorded(group: &str, units: impl Iterator<Item = Unit>, scopes: &[Scope], partial: bool) {
    let path = recorded_path(group);
    // `PSINODE_ADMISSION_RECORD_RUST=1`: the file is written from what
    // this crate decides (the rule moved here first; the C++ reference is
    // then held to the file). Not for a partial group: its units are of
    // one machine.
    let units: Vec<Unit> = units.collect();
    if std::env::var_os("PSINODE_ADMISSION_RECORD_RUST").is_some() && !partial {
        let mut text = String::new();
        for unit in &units {
            let _ = write!(text, "{}", key(&unit.id));
            for &scope in scopes {
                let lines: Vec<String> = unit.cases.iter().map(|case| judge(case, scope)).collect();
                let _ = write!(text, "\t{}", digest(scope, &lines));
            }
            text.push('\n');
        }
        std::fs::write(&path, text).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
        println!(
            "{group}: {} units written to {}",
            units.len(),
            path.display()
        );
        return;
    }
    let text = std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    let recorded: HashMap<&str, &str> = text
        .lines()
        .filter_map(|line| line.split_once('\t'))
        .collect();
    let mut tally = Tally::default();
    let mut seen = 0usize;
    for unit in units {
        tally.units += 1;
        tally.inputs += unit.cases.len();
        let Some(expected) = recorded.get(key(&unit.id)) else {
            tally.unrecorded += 1;
            if !partial {
                tally.fail(format!("{}: not in {}", unit.id, path.display()));
            }
            continue;
        };
        seen += 1;
        let mut actual = Vec::new();
        for &scope in scopes {
            let lines: Vec<String> = unit.cases.iter().map(|case| judge(case, scope)).collect();
            tally.judgments += lines.len();
            tally.accepted += lines.iter().filter(|l| verdict(l) == 'A').count();
            actual.push(digest(scope, &lines));
            if actual.last().map(String::as_str) != expected.split('\t').nth(actual.len() - 1) {
                let mut message = format!(
                    "{}: recorded {}, here {}",
                    unit.id,
                    expected
                        .split('\t')
                        .nth(actual.len() - 1)
                        .unwrap_or("nothing"),
                    actual[actual.len() - 1]
                );
                for (case, line) in unit.cases.iter().zip(&lines) {
                    let _ = write!(message, "\n    {}: {}", case.id, line);
                }
                tally.fail(message);
            }
        }
    }
    if !partial && seen != recorded.len() {
        tally.fail(format!(
            "{} has {} units, {} were produced",
            path.display(),
            recorded.len(),
            seen
        ));
    }
    tally.finish(group, "all as recorded from the C++ reference");
}

/// Runs the C++ tool and compares line with line.
fn run_live(group: &str, units: impl Iterator<Item = Unit>, scopes: &[Scope]) {
    let tool = reference_tool()
        .expect("PSINODE_ADMISSION_REFERENCE must name cpp-reference/build/admission-reference");
    let record = std::env::var_os("PSINODE_ADMISSION_RECORD").is_some();
    let mut references: Vec<Reference> = scopes.iter().map(|&s| Reference::new(&tool, s)).collect();
    let mut tally = Tally::default();
    let mut out = String::new();
    let mut verdicts_differ = 0usize;
    let mut lines_differ = 0usize;
    for unit in units {
        tally.units += 1;
        tally.inputs += unit.cases.len();
        let _ = write!(out, "{}", key(&unit.id));
        for (reference, &scope) in references.iter_mut().zip(scopes) {
            let theirs = reference.judge(&unit.cases);
            tally.judgments += theirs.len();
            tally.accepted += theirs.iter().filter(|l| verdict(l) == 'A').count();
            let _ = write!(out, "\t{}", digest(scope, &theirs));
            for (case, cpp) in unit.cases.iter().zip(&theirs) {
                let rust = judge(case, scope);
                if &rust != cpp {
                    if verdict(&rust) != verdict(cpp) {
                        verdicts_differ += 1;
                    }
                    lines_differ += 1;
                    tally.fail(format!(
                        "{} ({}):\n    C++:  {}\n    Rust: {}",
                        case.id,
                        scope_name(scope),
                        cpp,
                        rust
                    ));
                }
            }
        }
        out.push('\n');
    }
    for reference in &references {
        for (id, what) in &reference.failures {
            println!("{group}: the C++ tool failed on {id}: {what}");
        }
    }
    println!(
        "{group}: {verdicts_differ} verdicts differ, {lines_differ} lines differ (costs, measure, entry points or reason)"
    );
    if record {
        let path = recorded_path(group);
        std::fs::write(&path, out).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
        println!("{group}: recorded in {}", path.display());
    }
    tally.finish(group, "all equal to the C++ reference, line for line");
}

// ---------------------------------------------------------------- recorded

#[test]
fn recorded_structured_corpus() {
    check_recorded(
        "structured",
        singles(read_pack("structured.pack")),
        BOTH,
        false,
    );
}

#[test]
fn recorded_spec_testsuite() {
    check_recorded("spec", singles(read_pack("spec.pack")), BOTH, false);
}

#[test]
fn recorded_repo_modules() {
    check_recorded("repo", singles(repo_modules()), ALL, false);
}

#[test]
fn recorded_at_ceilings() {
    check_recorded("ceilings", singles(ceiling_cases()), BOTH, false);
}

#[test]
fn recorded_limit_probes() {
    check_recorded("probes", singles(probes()), BOTH, false);
}

/// The fuzz-style test: more than 200,000 mutated modules, none of which may
/// panic (a panic is a line that no recorded result has), and each with the
/// verdict, costs and reason the C++ gave.
#[test]
fn recorded_mutations() {
    check_recorded(
        "mutations",
        mutations(pack_seeds(), MUTATIONS_PER_SEED),
        BOTH,
        false,
    );
}

#[test]
fn recorded_machine_modules() {
    let modules = machine_modules();
    if modules.is_empty() {
        if std::env::var_os("PSINODE_REQUIRE").is_some_and(|v| v == "1") {
            panic!(
                "PSINODE_REQUIRE=1: no module; PSINODE_ADMISSION_MODULES must name the C++ build directory (its *.wasm): {:?}",
                std::env::var_os("PSINODE_ADMISSION_MODULES")
            );
        }
        println!("machine modules: PSINODE_ADMISSION_MODULES is not set; nothing compared");
        return;
    }
    check_recorded("machine", singles(modules), ALL, true);
}

/// Limit probes are built to be admitted or refused: this is what says the
/// probes probe (a probe that is refused for another reason than its limit
/// would agree with the C++ and test nothing).
#[test]
fn limit_probes_stand_where_they_were_built() {
    let mut wrong = Vec::new();
    let mut checked = 0;
    for case in probes() {
        let Some(expect) = case.expect else { continue };
        checked += 1;
        let line = judge(&case, Scope::Module);
        if (verdict(&line) == 'A') != expect {
            wrong.push(format!("{}: {}", case.id, line));
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
    println!("{checked} probes stand where they were built");
    assert!(checked > 150, "{checked} probes");
}

/// The tables written out in this crate against the C++ ones, as the
/// reference tool printed them (`--members`, `--host-functions`).
#[test]
fn recorded_tables() {
    if std::env::var_os("PSINODE_ADMISSION_RECORD_RUST").is_some() {
        std::fs::write(recorded_path("host-functions"), host_functions_text()).expect("written");
    }
    assert_eq!(
        members_text(),
        read_recorded("members"),
        "VmOptions::MEMBERS"
    );
    assert_eq!(
        host_functions_text(),
        read_recorded("host-functions"),
        "the host function tables"
    );
}

fn read_recorded(name: &str) -> String {
    let path = recorded_path(name);
    std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()))
}

/// THE LINES OF THE RECORDED FILES THAT THE C++ TOOL HAS NOT PRINTED ARE
/// NAMED, AND THE LIST CANNOT GO STALE. The recorded files are what the
/// reference tool of the C++ admission printed. Where a rule was built
/// here first, a line of them is set by hand to what this crate says
/// until the tool is run again, and `recorded/NOT-YET-PRINTED-BY-CPP.txt`
/// names every such line: the recorded file, a tab, and the line as that
/// file holds it. This fails when the list names a line its file does not
/// hold (the tool printed another, or somebody changed one of the two
/// alone), when it names a file that is not recorded, and when it is
/// there with nothing in it. With the tool run and the two agreeing, the
/// list is deleted, and there is nothing to ask.
#[test]
fn the_lines_not_yet_printed_by_the_cpp_tool_are_in_the_recorded_files() {
    let path = data_dir()
        .join("recorded")
        .join("NOT-YET-PRINTED-BY-CPP.txt");
    let Ok(list) = std::fs::read_to_string(&path) else {
        return;
    };
    let mut named = 0;
    for entry in list
        .lines()
        .filter(|line| !line.starts_with('#') && !line.is_empty())
    {
        let (file, line) = entry
            .split_once('\t')
            .unwrap_or_else(|| panic!("no tab after the file's name: {entry:?}"));
        let group = file
            .strip_suffix(".txt")
            .unwrap_or_else(|| panic!("not a recorded file: {file:?}"));
        let recorded = read_recorded(group);
        assert!(
            recorded.lines().any(|held| held == line),
            "{file} does not hold the line the list names: {line:?}"
        );
        named += 1;
    }
    assert!(named != 0, "{} names no line: delete it", path.display());
}

fn members_text() -> String {
    let mut text = String::new();
    for member in psizam::admission::VmOptions::MEMBERS {
        let _ = writeln!(
            text,
            "{} {} {}",
            member.name, member.default, member.ceiling
        );
    }
    text
}

fn host_functions_text() -> String {
    let mut text = String::new();
    let hex = |types: &[u8]| types.iter().map(|t| format!("{t:02x}")).collect::<String>();
    for (list, table) in [
        ("consensus", psizam::admission::HOST_FUNCTIONS),
        ("local", psizam::admission::LOCAL_HOST_FUNCTIONS),
    ] {
        for f in table {
            let _ = writeln!(
                text,
                "{list} {} {} ({})->({})",
                f.module,
                f.name,
                hex(f.params),
                hex(f.results)
            );
        }
    }
    text
}

// -------------------------------------------------------------------- live

#[test]
#[ignore = "needs the C++ reference tool: see the top of this file"]
fn live_structured_corpus() {
    run_live("structured", singles(read_pack("structured.pack")), BOTH);
}

#[test]
#[ignore = "needs the C++ reference tool: see the top of this file"]
fn live_spec_testsuite() {
    run_live("spec", singles(read_pack("spec.pack")), BOTH);
}

#[test]
#[ignore = "needs the C++ reference tool: see the top of this file"]
fn live_repo_modules() {
    run_live("repo", singles(repo_modules()), ALL);
}

#[test]
#[ignore = "needs the C++ reference tool: see the top of this file"]
fn live_at_ceilings() {
    run_live("ceilings", singles(ceiling_cases()), BOTH);
}

#[test]
#[ignore = "needs the C++ reference tool: see the top of this file"]
fn live_limit_probes() {
    run_live("probes", singles(probes()), BOTH);
}

#[test]
#[ignore = "needs the C++ reference tool: see the top of this file"]
fn live_mutations() {
    run_live(
        "mutations",
        mutations(pack_seeds(), MUTATIONS_PER_SEED),
        BOTH,
    );
}

#[test]
#[ignore = "needs the C++ reference tool and PSINODE_ADMISSION_MODULES"]
fn live_machine_modules() {
    let modules = machine_modules();
    assert!(
        !modules.is_empty(),
        "PSINODE_ADMISSION_MODULES names no module"
    );
    run_live("machine", singles(modules), ALL);
}

/// Mutations of the modules found on this machine. Not recorded: the seeds
/// are not in the repository.
#[test]
#[ignore = "needs the C++ reference tool and PSINODE_ADMISSION_MODULES"]
fn live_machine_module_mutations() {
    let modules = machine_modules();
    assert!(
        !modules.is_empty(),
        "PSINODE_ADMISSION_MODULES names no module"
    );
    std::env::remove_var("PSINODE_ADMISSION_RECORD");
    run_live(
        "machine-mutations",
        mutations(modules, MUTATIONS_PER_MACHINE_MODULE),
        &[Scope::Module, Scope::Local],
    );
}

#[test]
#[ignore = "needs the C++ reference tool: see the top of this file"]
fn live_tables() {
    let tool = reference_tool().expect("PSINODE_ADMISSION_REFERENCE");
    let run = |args: &[&str]| -> String {
        let output = std::process::Command::new(&tool)
            .args(args)
            .output()
            .expect("the tool runs");
        assert!(output.status.success(), "{args:?}");
        String::from_utf8(output.stdout).expect("text")
    };
    let members = run(&["--members"]);
    let host_functions = run(&["--host-functions"]);
    if std::env::var_os("PSINODE_ADMISSION_RECORD").is_some() {
        std::fs::write(recorded_path("members"), &members).expect("written");
        std::fs::write(recorded_path("host-functions"), &host_functions).expect("written");
    }
    assert_eq!(members_text(), members, "VmOptions::MEMBERS");
    assert_eq!(
        host_functions_text(),
        host_functions,
        "the host function tables"
    );

    // The code version and the configuration at its ceilings, which the
    // stream does not carry: by file.
    let dir = std::path::Path::new(env!("CARGO_TARGET_TMPDIR"));
    let file = dir.join("psinode-admission-service.wasm");
    let service = Builder::service().build();
    std::fs::write(&file, &service).expect("written");
    let file = file.to_str().expect("a UTF-8 path");
    // (Not version 2: the Rust node has its tail calls first, and the
    // native node program written in C++ refuses the version until its half
    // is built. Then 2 belongs here: doc/consensus/tail-calls.md.)
    for version in [0u8, 1, 3, 255] {
        for (scope, name) in [(Scope::Chain, "service"), (Scope::Module, "module")] {
            let cpp = run(&["--mode", name, "--vm-version", &version.to_string(), file]);
            let rust = line(
                &psizam::admission::admit_with(
                    &service,
                    &psizam::admission::VmOptions::default(),
                    version,
                    scope,
                ),
                scope,
            );
            assert_eq!(cpp, format!("{rust}\t{file}\n"), "vmVersion {version}");
        }
    }
    let cpp = run(&["--ceiling", file]);
    let rust = line(
        &psizam::admission::admit_with(
            &service,
            &psizam::admission::VmOptions::at_ceiling(),
            0,
            Scope::Chain,
        ),
        Scope::Chain,
    );
    assert_eq!(cpp, format!("{rust}\t{file}\n"), "at the ceilings");
}
