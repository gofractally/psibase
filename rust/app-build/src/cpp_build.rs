//! The whole build of an app's C++ parts: every place it takes a thing
//! from is named, everything that can be refused is refused before a
//! compiler is run, and then the library, the parts' own commands and
//! the optimiser are run, each command said first.
//!
//! EVERY PLACE IS NAMED, by an option of the command or else by a
//! variable, and none is ever looked for or chosen for the one who
//! builds ([`places`]):
//!
//! | what | option | variable |
//! |---|---|---|
//! | the toolchain's folder | `--toolchain` | `WASI_SDK_PREFIX` |
//! | the psibase source tree | `--psibase` | `APP_BUILD_PSIBASE` |
//! | Boost's headers | `--boost` | `APP_BUILD_BOOST` |
//! | the cache of the compiled library | `--cache` | `APP_BUILD_CACHE` |
//! | Binaryen's `wasm-opt`, the program | `--wasm-opt` | `APP_BUILD_WASM_OPT` |
//! | the archives of outside libraries | `--archives` | `APP_BUILD_ARCHIVES` |
//!
//! The last is asked only of a build that needs it: one with a C++ part
//! that uses an outside library ([`crate::outside`]). Such a build with
//! no folder named, or without the library's archive in it, refuses
//! before anything is unpacked or run. Nothing is fetched.
//!
//! THE OPTIMISER IS NAMED OR THE BUILD REFUSES. The one other way is the
//! plain choice `--not-optimised`: then the build stops after the link,
//! no part gets its `<kind>.wasm`, and what is left is named
//! `<kind>.not-optimised.wasm` and is said to be not optimised wherever
//! it is shown ([`Made`]).

use crate::cpp::{self, Kit, Library};
use crate::{kit, library, outside, App, Language, Origin, Role};
use std::ffi::{OsStr, OsString};
use std::fs;
use std::path::{Path, PathBuf};

pub const PSIBASE_VARIABLE: &str = "APP_BUILD_PSIBASE";
pub const BOOST_VARIABLE: &str = "APP_BUILD_BOOST";
pub const CACHE_VARIABLE: &str = "APP_BUILD_CACHE";

/// What the command was given after the project and the folder of what
/// is built.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Given {
    pub toolchain: Option<OsString>,
    pub psibase: Option<OsString>,
    pub boost: Option<OsString>,
    pub cache: Option<OsString>,
    pub archives: Option<OsString>,
    pub optimiser: Option<OsString>,
    /// The plain choice to stop after the link.
    pub not_optimised: bool,
    /// How many compilers may run at one time.
    pub jobs: Option<usize>,
}

impl Given {
    /// Reads the options: `--toolchain <folder>`, `--psibase <folder>`,
    /// `--boost <folder>`, `--cache <folder>`, `--archives <folder>`,
    /// `--wasm-opt <program>`, `--not-optimised`, `--jobs <number>`. A
    /// word that is none of them is refused, never passed over.
    pub fn from_words(words: &[&str]) -> Result<Given, String> {
        let mut given = Given::default();
        let mut words = words.iter();
        while let Some(&option) = words.next() {
            if option == "--not-optimised" {
                given.not_optimised = true;
                continue;
            }
            let place = match option {
                "--toolchain" => &mut given.toolchain,
                "--psibase" => &mut given.psibase,
                "--boost" => &mut given.boost,
                "--cache" => &mut given.cache,
                "--archives" => &mut given.archives,
                "--wasm-opt" => &mut given.optimiser,
                "--jobs" => {
                    given.jobs =
                        match words.next().map(|jobs| jobs.parse()) {
                            Some(Ok(jobs)) if jobs > 0 => Some(jobs),
                            _ => return Err(
                                "--jobs is followed by how many compilers may run at one time: \
                                 a number, 1 or more"
                                    .to_string(),
                            ),
                        };
                    continue;
                }
                other => {
                    return Err(format!(
                        "`{other}` is not an option of build-cpp. Its options: --toolchain, \
                         --psibase, --boost, --cache, --archives, --wasm-opt, --not-optimised, \
                         --jobs"
                    ))
                }
            };
            match words.next() {
                Some(value) if !value.starts_with("--") => *place = Some(OsString::from(value)),
                _ => return Err(format!("{option} is followed by what it names")),
            }
        }
        Ok(given)
    }
}

/// Where each thing the build takes is.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Places {
    /// The toolchain's folder ([`cpp::toolchain`]).
    pub toolchain: PathBuf,
    /// The psibase source tree: the one that holds [`kit::DESCRIPTION`].
    pub psibase: PathBuf,
    /// The folder of an unpacked Boost that holds `boost`.
    pub boost: PathBuf,
    /// The cache of psibase's compiled library ([`crate::library`]).
    pub cache: PathBuf,
    /// Binaryen's `wasm-opt`; `None` is the choice to stop after the
    /// link.
    pub optimiser: Option<PathBuf>,
    /// The folder that holds the archive of each outside library a C++
    /// part uses ([`outside::archive`]); `None`: none is named, which
    /// stops only a build that needs one.
    pub archives: Option<PathBuf>,
}

fn named(given: &Option<OsString>, variable: Option<OsString>) -> Option<PathBuf> {
    match given.clone().or(variable) {
        Some(place) if !place.is_empty() => Some(PathBuf::from(place)),
        _ => None,
    }
}

/// The places, each as the command was given it, else as its variable
/// names it (`variable` is how the environment is asked). A place that
/// is named nowhere stops the build, in words: nothing is looked for,
/// and no folder is chosen for the one who builds. The one place that
/// may be named nowhere is the folder of the archives: it is asked where
/// a part uses an outside library ([`build`]).
pub fn places(
    given: &Given,
    variable: &dyn Fn(&str) -> Option<OsString>,
) -> Result<Places, String> {
    let toolchain = cpp::toolchain(
        given.toolchain.as_deref(),
        variable(cpp::TOOLCHAIN_VARIABLE).as_deref(),
    )?;
    let psibase = named(&given.psibase, variable(PSIBASE_VARIABLE)).ok_or_else(|| {
        format!(
            "no psibase source tree is named: psibase's own library is compiled from its \
             sources, and nothing says where they are. Name the tree's folder (the one that \
             holds {}) with --psibase or in {PSIBASE_VARIABLE}. No other place is tried",
            kit::DESCRIPTION
        )
    })?;
    let boost = named(&given.boost, variable(BOOST_VARIABLE)).ok_or_else(|| {
        format!(
            "no Boost is named: psibase's headers ask for Boost's, and nothing says where they \
             are. Name the folder of an unpacked Boost (the one that holds `boost`) with \
             --boost or in {BOOST_VARIABLE}. It is never searched for"
        )
    })?;
    let cache = named(&given.cache, variable(CACHE_VARIABLE)).ok_or_else(|| {
        format!(
            "no cache is named: psibase's library is compiled once and kept, and nothing says \
             in which folder. Name one with --cache or in {CACHE_VARIABLE}. No folder is \
             chosen for you"
        )
    })?;
    let optimiser = if given.not_optimised {
        if given.optimiser.is_some() {
            return Err(
                "--wasm-opt and --not-optimised are both said: the one names the optimiser, \
                 the other is the choice to run none"
                    .to_string(),
            );
        }
        None
    } else {
        let variable = variable(cpp::OPTIMISER_VARIABLE);
        Some(named(&given.optimiser, variable).ok_or_else(|| {
            format!(
                "no optimiser is named: a module is optimised by Binaryen's wasm-opt ({} or \
                 newer), which is not of the toolchain, and nothing says where it is. Name \
                 the program itself with --wasm-opt or in {}. It is never taken from PATH. Or \
                 say --not-optimised: then the build stops after the link, and what it leaves \
                 is named <kind>{} and is not what a deploy takes",
                cpp::OPTIMISER_AT_LEAST,
                cpp::OPTIMISER_VARIABLE,
                cpp::NOT_OPTIMISED
            )
        })?)
    };
    Ok(Places {
        toolchain,
        psibase,
        boost,
        cache,
        optimiser,
        archives: named(&given.archives, variable(outside::ARCHIVES_VARIABLE)),
    })
}

/// One part's module, as the build left it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Made {
    pub role: Role,
    /// `<built>/<kind>.wasm`, or where no optimiser was run
    /// `<built>/<kind>.not-optimised.wasm`.
    pub module: PathBuf,
    pub optimised: bool,
}

impl std::fmt::Display for Made {
    /// The file; one that is not optimised is said to be so.
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}", self.module.display())?;
        if !self.optimised {
            write!(f, "  NOT OPTIMISED: not what a deploy takes")?;
        }
        Ok(())
    }
}

/// Builds the app's C++ parts into `built`, and gives back each part's
/// module. An app with no C++ part has none, and nothing is asked or
/// run for it.
///
/// REFUSED BEFORE ANYTHING IS COMPILED: a tree with no kit, a PSIO that
/// is not at its pin, a Boost of another version, an optimiser that is
/// not one or is too old, a part this build does not build yet, a part
/// that asks for the interface of a service outside the base, and an
/// outside library whose archive is not in a folder that is named or is
/// of other bytes than its table names (every archive is held to its
/// handle before any is unpacked: [`outside::held`]). Then each outside
/// library is taken from its archive ([`outside::take`]); the library
/// is made, or found in the cache; and each part's commands are run in
/// order. Every command is said (`say`) before it is run, and what a
/// program said after it.
pub fn build(
    project: &Path,
    app: &App,
    built: &Path,
    places: &Places,
    jobs: usize,
    say: &mut dyn FnMut(&str),
) -> Result<Vec<Made>, String> {
    let cpp = |unit: &&crate::Unit| matches!(unit.language, Language::Cpp { .. });
    if !app.units.iter().any(|unit| cpp(&unit)) {
        return Ok(Vec::new());
    }
    let description = kit::read(&places.psibase)?;
    kit::psio_is_at_its_pin(&places.psibase, &description)?;
    kit::boost_is(&places.boost, &description)?;
    if let Some(optimiser) = &places.optimiser {
        cpp::optimiser_is(optimiser)?;
    }
    let version = library::version_of(&places.toolchain)?;
    let plan = library::plan(
        &places.psibase,
        &description,
        &places.boost,
        &places.toolchain,
        &version,
        &places.cache,
    )?;
    cpp::built_so_far(app)?;
    cpp::asks_for_the_base_only(project, app, &description, &places.psibase)?;
    // The outside libraries the C++ parts use (no other part names one):
    // every archive is found, and then every one is held to its
    // handle, before any is unpacked.
    let pinned: Vec<&crate::Library> = app
        .libraries
        .iter()
        .filter(|library| matches!(library.origin, Origin::Outside { .. }))
        .collect();
    let mut archives = Vec::new();
    for library in &pinned {
        archives.push(outside::archive(library, places.archives.as_deref())?);
    }
    for (library, archive) in pinned.iter().zip(&archives) {
        outside::held(library, archive)?;
    }
    let mut taken = Vec::new();
    for (library, archive) in pinned.iter().zip(&archives) {
        let library = outside::take(library, archive, built)?;
        say(&format!(
            "[outside] {}: {} unpacked into {}, {} sources",
            library.name,
            archive.display(),
            library.folder.display(),
            library.sources.len()
        ));
        taken.push(library);
    }
    let with = Kit {
        toolchain: places.toolchain.clone(),
        library: Library {
            headers: description.header_folders(&places.psibase, &places.boost),
            compiled: plan.folder.clone(),
            made_by: plan.made_by(),
        },
        optimiser: places.optimiser.clone(),
        outside: taken,
    };
    let commands = cpp::commands(project, app, built, &with)?;

    let done = library::make(&plan, jobs, say)?;
    say(&format!(
        "[library] {} ({}): {} of {} sources compiled now, the others kept",
        with.library.compiled.display(),
        with.library.made_by,
        done.compiled.len(),
        plan.objects.len()
    ));
    for command in &commands {
        say(&command.to_string());
        let said = cpp::run(command)?;
        if !said.trim().is_empty() {
            say(said.trim_end());
        }
    }

    let mut made = Vec::new();
    for unit in app.units.iter().filter(cpp) {
        let module = built.join(unit.role.built());
        if places.optimiser.is_some() {
            made.push(Made {
                role: unit.role,
                module,
                optimised: true,
            });
            continue;
        }
        // No optimiser was run: a module of that name from a build
        // before is not this build's, and does not stay to pass for it.
        if module.exists() {
            fs::remove_file(&module).map_err(|why| format!("{}: {why}", module.display()))?;
        }
        let kind = unit.role.built();
        let kind = kind.trim_end_matches(".wasm");
        made.push(Made {
            role: unit.role,
            module: built.join(format!("{kind}{}", cpp::NOT_OPTIMISED)),
            optimised: false,
        });
    }
    Ok(made)
}

/// The environment, as [`places`] asks it.
pub fn environment(name: &str) -> Option<OsString> {
    std::env::var_os(OsStr::new(name))
}
