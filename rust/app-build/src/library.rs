//! psibase's service library, compiled by this build into a cache.
//!
//! NOTHING OF THE LIBRARY IS TAKEN READY-MADE. Every source the kit of
//! the psibase tree names ([`crate::kit`]) is compiled here, by the same
//! toolchain and with the same options as a service's own sources
//! ([`crate::cpp`]), and the objects are put into the static libraries a
//! service is linked with. Two of those are a library OF THE TOOLCHAIN
//! with one member taken out and one of psibase's put in; they are made
//! here too, from the toolchain's own file.
//!
//! WHAT IS COMPILED ONCE IS KEPT, in a folder the one who builds names:
//!
//! ```text
//! <cache>/objects/<key>/<source's file name>.o     one compiled source
//! <cache>/library/<key>/lib<name>.a                the libraries, whole
//! ```
//!
//! An object's key is a hash of everything its bytes follow from: what
//! the toolchain says it is, every word the compiler is given, the
//! source's bytes, the bytes of the files beside the source that are not
//! sources themselves, and, where it is compiled with the kit's headers,
//! the bytes of every one of them (of Boost, the file that says its
//! version). So one changed byte of a source compiles that source again
//! and no other; a changed header, option or toolchain compiles again
//! everything that was given it. The libraries' key is a hash of their
//! objects' keys, in order, and of the toolchain's libraries that are
//! changed.
//!
//! An entry is never written in its place: an object is written by the
//! compiler under another name and renamed when whole, and the libraries
//! are made in a folder of their own that is renamed when all are there.
//! So builds that run at one time can share a cache, and a build that is
//! cut short leaves nothing that passes for an entry. Nothing is ever
//! removed from the cache by this build.

use crate::cpp;
use crate::kit::Description;
use sha2::{Digest, Sha256};
use std::fmt;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Mutex;

/// One source of the library, as it is compiled.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Object {
    /// The library it is a member of.
    pub library: String,
    /// The source, by its path in the psibase tree.
    pub source: String,
    pub program: PathBuf,
    pub args: Vec<String>,
    /// What names it in the cache.
    pub key: String,
    /// Where it is in the cache.
    pub file: PathBuf,
}

impl fmt::Display for Object {
    /// One line: the library, the source, and the command as a shell
    /// takes it.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "[library {}] {}: {}",
            self.library,
            self.source,
            cpp::word(&self.program.display().to_string())
        )?;
        for arg in &self.args {
            write!(f, " {}", cpp::word(arg))?;
        }
        Ok(())
    }
}

/// One library, `lib<name>.a`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Archive {
    pub name: String,
    /// Its objects, in the cache, in the kit's order.
    pub objects: Vec<PathBuf>,
    /// The library of the toolchain it is a changed copy of.
    pub changes: Option<Changed>,
}

/// A library of the toolchain, and the member that leaves the copy.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Changed {
    pub from: PathBuf,
    pub without: String,
}

/// The whole library: what is compiled, what it is put into, and where
/// in the cache each thing is. Nothing is made by planning it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Plan {
    pub objects: Vec<Object>,
    pub archives: Vec<Archive>,
    /// What names the libraries in the cache.
    pub key: String,
    /// The folder of the libraries: `<cache>/library/<key>`.
    pub folder: PathBuf,
    /// The toolchain's program that makes a library.
    pub archiver: PathBuf,
    /// The first line of what the toolchain says it is.
    pub toolchain: String,
}

impl Plan {
    /// One line that says what made the libraries of [`Plan::folder`]
    /// ([`cpp::Library::made_by`]): this build, and what they follow
    /// from.
    pub fn made_by(&self) -> String {
        format!(
            "compiled by app-build, cache entry {}: every source's bytes, the words the \
             compiler was given, and the toolchain `{}`",
            self.key, self.toolchain
        )
    }
}

/// What the toolchain says it is: what its compiler answers to
/// `--version`, and its file `VERSION` where it has one. It is what the
/// tree's own build files a compiled library under (`wasm/CMakeLists.txt`,
/// `DEP_COMPILER_VERSION`).
pub fn version_of(toolchain: &Path) -> Result<String, String> {
    let compiler = toolchain.join("bin/clang++");
    let not_one = |why: String| {
        format!(
            "{} is not a toolchain this build can use: {} {why}",
            toolchain.display(),
            compiler.display()
        )
    };
    let said = Command::new(&compiler)
        .arg("--version")
        .output()
        .map_err(|why| not_one(format!("could not be run ({why})")))?;
    if !said.status.success() {
        return Err(not_one(format!(
            "did not say its version (it ended with {})",
            said.status
        )));
    }
    let mut text = String::from_utf8_lossy(&said.stdout).into_owned();
    if let Ok(more) = fs::read_to_string(toolchain.join("VERSION")) {
        text.push_str(&more);
    }
    Ok(text)
}

/// A hash of things in order, each with its length before it.
struct Hash(Sha256);

impl Hash {
    fn of(what: &str) -> Hash {
        let mut hash = Hash(Sha256::new());
        hash.text(what);
        hash
    }

    fn bytes(&mut self, bytes: &[u8]) {
        self.0.update((bytes.len() as u64).to_le_bytes());
        self.0.update(bytes);
    }

    fn text(&mut self, text: &str) {
        self.bytes(text.as_bytes());
    }

    fn done(self) -> [u8; 32] {
        self.0.finalize().into()
    }

    /// As a name: sixty-four digits.
    fn name(self) -> String {
        self.done().iter().map(|b| format!("{b:02x}")).collect()
    }
}

fn read(file: &Path) -> Result<Vec<u8>, String> {
    fs::read(file).map_err(|why| format!("{}: {why}", file.display()))
}

/// The names in a folder, in order.
fn names(folder: &Path) -> Result<Vec<String>, String> {
    let fault = |why: std::io::Error| format!("{}: {why}", folder.display());
    let mut all = Vec::new();
    for entry in fs::read_dir(folder).map_err(fault)? {
        all.push(
            entry
                .map_err(fault)?
                .file_name()
                .to_string_lossy()
                .into_owned(),
        );
    }
    all.sort();
    Ok(all)
}

/// Every file of a folder, at any depth, into the hash: its path in the
/// folder and its bytes.
fn folder_into(hash: &mut Hash, folder: &Path, within: &str) -> Result<(), String> {
    for name in names(folder)? {
        let (at, path) = (folder.join(&name), format!("{within}{name}"));
        if at.is_dir() {
            folder_into(hash, &at, &format!("{path}/"))?;
        } else {
            hash.text(&path);
            hash.bytes(&read(&at)?);
        }
    }
    Ok(())
}

fn is_source(name: &str) -> bool {
    name.ends_with(".cpp") || name.ends_with(".c")
}

/// The files beside a source that are not sources: what a source asks
/// for in quotes.
fn beside(folder: &Path) -> Result<[u8; 32], String> {
    let mut hash = Hash::of("beside");
    for name in names(folder)? {
        let at = folder.join(&name);
        if !is_source(&name) && at.is_file() {
            hash.text(&name);
            hash.bytes(&read(&at)?);
        }
    }
    Ok(hash.done())
}

/// Plans the library of the psibase tree `psibase`, whose kit is `kit`:
/// every compile, each library, and by their keys where each is in
/// `cache`. `version` is what the toolchain says it is ([`version_of`]).
/// The sources and the headers are read; nothing is made.
pub fn plan(
    psibase: &Path,
    kit: &Description,
    boost: &Path,
    toolchain: &Path,
    version: &str,
    cache: &Path,
) -> Result<Plan, String> {
    let folders = kit.header_folders(psibase, boost);
    // Every header a source can be given: each folder but Boost's whole,
    // and of Boost the file that says which Boost it is.
    let mut headers = Hash::of("headers");
    for folder in &folders {
        if folder == boost {
            headers.bytes(&read(&boost.join(crate::kit::BOOST_VERSION_FILE))?);
        } else {
            folder_into(&mut headers, folder, "")?;
        }
    }
    let headers = headers.done();

    let mut whole = Hash::of("app-build library 1");
    whole.text(version);
    let mut objects = Vec::new();
    let mut archives = Vec::new();
    for made in &kit.libraries {
        whole.text(&made.name);
        let mut defines: Vec<String> = Vec::new();
        if made.headers {
            defines.extend(cpp::PSIO.iter().map(|define| define.to_string()));
        }
        defines.extend(made.defines.iter().map(|define| format!("-D{define}")));
        let given: &[PathBuf] = if made.headers { &folders } else { &[] };

        let mut members: Vec<PathBuf> = Vec::new();
        for source in &made.sources {
            let at = psibase.join(source);
            let (program, mut args) = cpp::compiles(toolchain, source, &defines, given);
            let name = format!("{}.o", source.rsplit('/').next().unwrap_or(source));
            if members.iter().any(|other| other.ends_with(&name)) {
                return Err(format!(
                    "{}: the library `{}` has two sources named `{}`: its members are named \
                     for their sources' file names, and each is of one name",
                    crate::kit::DESCRIPTION,
                    made.name,
                    name.trim_end_matches(".o")
                ));
            }
            let mut hash = Hash::of("app-build object 1");
            hash.text(version);
            hash.text(&program.display().to_string());
            for arg in &args {
                hash.text(arg);
            }
            hash.text(&at.display().to_string());
            hash.bytes(&read(&at)?);
            // (a source has a folder: its path is of the tree)
            hash.bytes(&beside(at.parent().unwrap_or(psibase))?);
            if made.headers {
                hash.bytes(&headers);
            }
            let key = hash.name();
            let file = cache.join("objects").join(&key).join(&name);
            args.extend([
                "-o".to_string(),
                file.display().to_string(),
                "-c".to_string(),
                at.display().to_string(),
            ]);
            whole.text(&key);
            members.push(file.clone());
            objects.push(Object {
                library: made.name.clone(),
                source: source.clone(),
                program,
                args,
                key,
                file,
            });
        }
        let changes = match &made.changes {
            Some(changes) => {
                let from = cpp::toolchain_libraries(toolchain).join(&changes.library);
                let bytes = fs::read(&from).map_err(|why| {
                    format!(
                        "the toolchain has no {}, which psibase's library `{}` is a changed \
                         copy of ({}: {why})",
                        changes.library,
                        made.name,
                        from.display()
                    )
                })?;
                whole.text(&changes.library);
                whole.text(&changes.without);
                whole.bytes(&Hash(Sha256::new_with_prefix(&bytes)).done());
                Some(Changed {
                    from,
                    without: changes.without.clone(),
                })
            }
            None => {
                whole.text("");
                None
            }
        };
        archives.push(Archive {
            name: made.name.clone(),
            objects: members,
            changes,
        });
    }
    let key = whole.name();
    Ok(Plan {
        folder: cache.join("library").join(&key),
        key,
        objects,
        archives,
        archiver: toolchain.join("bin/llvm-ar"),
        toolchain: version.lines().next().unwrap_or_default().to_string(),
    })
}

/// What making the library did.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Done {
    /// The sources that were compiled now, in the plan's order.
    pub compiled: Vec<String>,
    /// How many sources were not: their objects, or the libraries they
    /// are in, were in the cache.
    pub kept: usize,
    /// The libraries were put together now; else they were in the cache.
    pub archived: bool,
}

/// Makes the library as planned. Where the libraries are in the cache,
/// nothing is run. Else the objects that are not in the cache are
/// compiled, at most `jobs` at a time, and the libraries are put
/// together. Every command that is run is said first, as a shell takes
/// it.
///
/// THE MEMBER THAT LEAVES A LIBRARY OF THE TOOLCHAIN IS LOOKED FOR FIRST,
/// before anything is compiled: where the toolchain's library does not
/// hold it, once, the build stops and says so (gofractally/psibase#3483).
pub fn make(plan: &Plan, jobs: usize, say: &mut dyn FnMut(&str)) -> Result<Done, String> {
    if plan.folder.is_dir() {
        return Ok(Done {
            compiled: Vec::new(),
            kept: plan.objects.len(),
            archived: false,
        });
    }
    for archive in &plan.archives {
        if let Some(changed) = &archive.changes {
            the_member_is_there(plan, &archive.name, changed, say)?;
        }
    }

    let missing: Vec<&Object> = plan
        .objects
        .iter()
        .filter(|object| !object.file.is_file())
        .collect();
    for object in &missing {
        say(&object.to_string());
    }
    let next = AtomicUsize::new(0);
    let failed: Mutex<Option<String>> = Mutex::new(None);
    std::thread::scope(|scope| {
        for _ in 0..jobs.clamp(1, missing.len().max(1)) {
            scope.spawn(|| loop {
                if failed.lock().unwrap().is_some() {
                    break;
                }
                let Some(object) = missing.get(next.fetch_add(1, Ordering::SeqCst)) else {
                    break;
                };
                if let Err(why) = compile(object) {
                    failed.lock().unwrap().get_or_insert(why);
                    break;
                }
            });
        }
    });
    if let Some(why) = failed.into_inner().unwrap() {
        return Err(why);
    }

    archive(plan, say)?;
    Ok(Done {
        compiled: missing.iter().map(|object| object.source.clone()).collect(),
        kept: plan.objects.len() - missing.len(),
        archived: true,
    })
}

/// A name for a thing that is being made, which no other build has.
fn being_made(of: &Path) -> PathBuf {
    static NEXT: AtomicUsize = AtomicUsize::new(0);
    let mut name = of.as_os_str().to_owned();
    name.push(format!(
        ".being-made-{}-{}",
        std::process::id(),
        NEXT.fetch_add(1, Ordering::SeqCst)
    ));
    PathBuf::from(name)
}

/// Compiles one object into the cache. The compiler is given another
/// name for it, in the same folder, and the object gets its own name
/// when the compiler has ended well: the one word of the command that is
/// not as it is shown.
fn compile(object: &Object) -> Result<(), String> {
    let label = format!("[library {}] {}", object.library, object.source);
    if let Some(folder) = object.file.parent() {
        fs::create_dir_all(folder)
            .map_err(|why| format!("{label}: {}: {why}", folder.display()))?;
    }
    let written = being_made(&object.file);
    let named = object.file.display().to_string();
    let args = object.args.iter().map(|arg| match arg {
        arg if *arg == named => written.display().to_string(),
        arg => arg.clone(),
    });
    let ended = Command::new(&object.program)
        .args(args)
        .stdin(std::process::Stdio::null())
        .output()
        .map_err(|why| {
            format!(
                "{label}: {} could not be run ({why})",
                object.program.display()
            )
        })?;
    let whole = ended.status.success() && written.is_file();
    if !whole || fs::rename(&written, &object.file).is_err() {
        let left = if written.is_file() {
            "its object was not kept"
        } else {
            "it left no object"
        };
        let _ = fs::remove_file(&written);
        let mut said = String::from_utf8_lossy(&ended.stdout).into_owned();
        said.push_str(&String::from_utf8_lossy(&ended.stderr));
        return Err(format!(
            "{label} failed: the command ended with {}, and {left}. The command, and what it \
             said:\n{object}\n{}",
            ended.status,
            said.trim_end()
        ));
    }
    Ok(())
}

/// Runs the toolchain's program that makes a library, and gives back
/// what it wrote.
fn ar(plan: &Plan, args: &[String], say: &mut dyn FnMut(&str)) -> Result<String, String> {
    let shown = std::iter::once(plan.archiver.display().to_string())
        .chain(args.iter().cloned())
        .map(|word| cpp::word(&word))
        .collect::<Vec<_>>()
        .join(" ");
    say(&format!("[library] {shown}"));
    let ended = Command::new(&plan.archiver)
        .args(args)
        .stdin(std::process::Stdio::null())
        .output()
        .map_err(|why| {
            format!(
                "[library] {} could not be run ({why})",
                plan.archiver.display()
            )
        })?;
    if !ended.status.success() {
        return Err(format!(
            "[library] failed: the command ended with {}. The command, and what it said:\n\
             {shown}\n{}",
            ended.status,
            String::from_utf8_lossy(&ended.stderr).trim_end()
        ));
    }
    Ok(String::from_utf8_lossy(&ended.stdout).into_owned())
}

/// How often `library` holds the member, and its members of a like name.
fn members(
    plan: &Plan,
    library: &Path,
    member: &str,
    say: &mut dyn FnMut(&str),
) -> Result<(usize, Vec<String>), String> {
    let listed = ar(plan, &["t".to_string(), library.display().to_string()], say)?;
    let like = member.split('.').next().unwrap_or_default();
    Ok((
        listed.lines().filter(|name| *name == member).count(),
        listed
            .lines()
            .filter(|name| *name != member && !like.is_empty() && name.contains(like))
            .map(|name| name.to_string())
            .collect(),
    ))
}

/// The toolchain's library holds the member that is to leave it, once.
fn the_member_is_there(
    plan: &Plan,
    name: &str,
    changed: &Changed,
    say: &mut dyn FnMut(&str),
) -> Result<(), String> {
    let library = changed
        .from
        .file_name()
        .unwrap_or_default()
        .to_string_lossy();
    let (member, from) = (&changed.without, changed.from.display());
    match members(plan, &changed.from, member, say)? {
        (1, _) => Ok(()),
        (0, like) => Err(format!(
            "the toolchain's {library} has no member `{member}` ({from}), so psibase's library \
             `{name}` cannot be made: it is that library with this member taken out and \
             psibase's own put in. With the member left in, a service is linked with the \
             toolchain's and not psibase's, and nothing says so (gofractally/psibase#3483). \
             Members of a like name: {}. Nothing was compiled",
            if like.is_empty() {
                "none".to_string()
            } else {
                like.join(", ")
            }
        )),
        (times, _) => Err(format!(
            "the toolchain's {library} holds the member `{member}` {times} times ({from}): \
             taking one out would leave another, so psibase's library `{name}` cannot be made \
             (gofractally/psibase#3483). Nothing was compiled"
        )),
    }
}

/// Puts the libraries together, in a folder of their own that gets its
/// name when all of them are in it.
fn archive(plan: &Plan, say: &mut dyn FnMut(&str)) -> Result<(), String> {
    let folder = being_made(&plan.folder);
    fs::create_dir_all(&folder).map_err(|why| format!("{}: {why}", folder.display()))?;
    let made: Result<(), String> = (|| {
        for archive in &plan.archives {
            let file = folder.join(format!("lib{}.a", archive.name));
            let file_text = file.display().to_string();
            let objects = archive
                .objects
                .iter()
                .map(|object| object.display().to_string());
            let Some(changed) = &archive.changes else {
                let words = ["rcs".to_string(), file_text].into_iter().chain(objects);
                ar(plan, &words.collect::<Vec<_>>(), say)?;
                continue;
            };
            // A copy of the toolchain's, the member out, psibase's in.
            say(&format!(
                "[library] copy {} to {}",
                changed.from.display(),
                file.display()
            ));
            fs::copy(&changed.from, &file)
                .map_err(|why| format!("{}: {why}", changed.from.display()))?;
            let out = ["d".to_string(), file_text.clone(), changed.without.clone()];
            ar(plan, &out, say)?;
            // (looked at, not taken on trust: the copy is without it)
            if members(plan, &file, &changed.without, say)?.0 != 0 {
                return Err(format!(
                    "[library] the copy of the toolchain's {} still holds the member `{}` after \
                     it was taken out ({}): psibase's library `{}` was not made",
                    changed.from.display(),
                    changed.without,
                    file.display(),
                    archive.name
                ));
            }
            let words = ["rs".to_string(), file_text].into_iter().chain(objects);
            ar(plan, &words.collect::<Vec<_>>(), say)?;
        }
        Ok(())
    })();
    if let Err(why) = made {
        let _ = fs::remove_dir_all(&folder);
        return Err(why);
    }
    // (another build made the same libraries meanwhile: its are these)
    if fs::rename(&folder, &plan.folder).is_err() {
        let _ = fs::remove_dir_all(&folder);
        if !plan.folder.is_dir() {
            return Err(format!(
                "{} could not be given its name {}",
                folder.display(),
                plan.folder.display()
            ));
        }
    }
    Ok(())
}
