//! The user's own files, for an app's client plugin: the chooser clpsi
//! shows, and what an app may then read or write.
//!
//! A plugin (and a view) has no file system. "Only the host touches the
//! outside": a plugin asks `host.pick_files` or `host.save_file`, CLPSI
//! shows a chooser of its own in its own colours ([`Picker`]: no view
//! draws it, and no module sees a path), and the plugin is answered with
//! numbers ([`psibase_client_plugin::host::Picked`]) that it reads or
//! writes by, in pieces.
//!
//! THE RULE ([`Grants`]): a handle is good only
//! - for the app whose plugin was given it (another app's plugin saying
//!   the same number is refused),
//! - while this session of clpsi lasts (nothing is kept on disk),
//! - for exactly a file the USER chose: in the chooser, or by naming it
//!   on clpsi's own command line; or, for a chosen folder, a plain file
//!   that was beneath it when it was chosen (links are not followed out
//!   of it, and names that begin with `.` are left out unless the user
//!   had the chooser show them).
//! A plugin cannot name a path: no host service takes one.

use anyhow::{anyhow, bail, Result};
use psibase_client_plugin::host::{Picked, MAX_READ};
use psibase_client_plugin::term::{self, Key};
use std::collections::{BTreeSet, HashMap};
use std::io::{Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};

/// The most files one chosen folder gives.
pub const MAX_FILES: usize = 65_536;
/// How deep a chosen folder is read.
const MAX_DEPTH: usize = 32;

struct Grant {
    path: PathBuf,
    name: String,
    /// Where it is beneath what was chosen (see `Picked::path`).
    rel: String,
    size: u64,
    /// A file being kept: where its bytes go until it is whole.
    part: Option<PathBuf>,
}

/// What the user chose, by app. See the rule at the top of the file.
pub struct Grants {
    next: u64,
    by_app: HashMap<String, HashMap<u64, Grant>>,
}

impl Default for Grants {
    fn default() -> Grants {
        // Numbers of this session's own: one of another session means
        // nothing here. (Below 2^53: a number in every language.)
        use std::hash::{BuildHasher, Hasher};
        let random = std::collections::hash_map::RandomState::new()
            .build_hasher()
            .finish();
        Grants {
            next: (random >> 12) | 1,
            by_app: HashMap::new(),
        }
    }
}

fn name_of(path: &Path) -> Result<String> {
    path.file_name()
        .and_then(|name| name.to_str())
        .map(str::to_string)
        .ok_or_else(|| anyhow!("{}: its name is not text", path.display()))
}

/// The plain files beneath `dir`, in the order of their names, each with
/// its path below `dir` (`/` between names).
fn walk(
    dir: &Path,
    below: &str,
    hidden: bool,
    depth: usize,
    out: &mut Vec<(PathBuf, String, u64)>,
) -> Result<()> {
    if depth > MAX_DEPTH {
        bail!("{}: folders more than {MAX_DEPTH} deep", dir.display());
    }
    let mut entries: Vec<std::fs::DirEntry> = std::fs::read_dir(dir)
        .map_err(|e| anyhow!("{}: {e}", dir.display()))?
        .collect::<std::io::Result<_>>()?;
    entries.sort_by_key(|entry| entry.file_name());
    for entry in entries {
        let Some(name) = entry.file_name().to_str().map(str::to_string) else {
            bail!("{}: a name in it is not text", dir.display())
        };
        if name.starts_with('.') && !hidden {
            continue;
        }
        // What the entry IS, not what a link points to: a link is not followed.
        let kind = entry.file_type()?;
        let rel = format!("{below}/{name}");
        if kind.is_dir() {
            walk(&entry.path(), &rel, hidden, depth + 1, out)?;
        } else if kind.is_file() {
            if out.len() >= MAX_FILES {
                bail!("more than {MAX_FILES} files in one folder");
            }
            out.push((entry.path(), rel, entry.metadata()?.len()));
        }
    }
    Ok(())
}

impl Grants {
    fn add(&mut self, app: &str, grant: Grant) -> Picked {
        self.next += 1;
        let picked = Picked {
            handle: self.next,
            name: grant.name.clone(),
            path: grant.rel.clone(),
            size: grant.size,
        };
        self.by_app
            .entry(app.to_string())
            .or_default()
            .insert(self.next, grant);
        picked
    }

    fn of(&self, app: &str, handle: u64) -> Result<&Grant> {
        self.by_app
            .get(app)
            .and_then(|grants| grants.get(&handle))
            .ok_or_else(|| anyhow!("that is not a file you chose for this app"))
    }

    /// The user chose `chosen` for `app` (in the chooser, or on the
    /// command line): a handle for each file, and for each file beneath a
    /// chosen folder. `files` / `folders`: what the plugin asked could be
    /// chosen. `hidden`: also the names that begin with `.`.
    pub fn grant(
        &mut self,
        app: &str,
        chosen: &[PathBuf],
        files: bool,
        folders: bool,
        hidden: bool,
    ) -> Result<Vec<Picked>> {
        let mut found: Vec<(PathBuf, String, u64)> = Vec::new();
        for path in chosen {
            // The user's word is for what the path leads to now.
            let path =
                std::fs::canonicalize(path).map_err(|e| anyhow!("{}: {e}", path.display()))?;
            let meta = std::fs::metadata(&path)?;
            let name = name_of(&path)?;
            if meta.is_dir() {
                if !folders {
                    bail!("{} is a folder: a file is asked for", path.display());
                }
                let before = found.len();
                walk(&path, &name, hidden, 0, &mut found)?;
                if found.len() == before {
                    bail!("{}: no file is in it", path.display());
                }
            } else if meta.is_file() {
                if !files {
                    bail!("{} is a file: a folder is asked for", path.display());
                }
                found.push((path, name, meta.len()));
            } else {
                bail!("{} is not a file", path.display());
            }
            if found.len() > MAX_FILES {
                bail!("more than {MAX_FILES} files");
            }
        }
        let mut picked = Vec::with_capacity(found.len());
        for (path, rel, size) in found {
            let name = name_of(&path)?;
            picked.push(self.add(
                app,
                Grant {
                    path,
                    name,
                    rel,
                    size,
                    part: None,
                },
            ));
        }
        Ok(picked)
    }

    pub fn info(&self, app: &str, handle: u64) -> Result<Picked> {
        let grant = self.of(app, handle)?;
        Ok(Picked {
            handle,
            name: grant.name.clone(),
            path: grant.rel.clone(),
            size: grant.size,
        })
    }

    /// Bytes of a chosen file. It is read as it is NOW: still a plain
    /// file at the place that was chosen (not a link put there since).
    pub fn read(&self, app: &str, handle: u64, offset: u64, length: u32) -> Result<Vec<u8>> {
        let grant = self.of(app, handle)?;
        if grant.part.is_some() {
            bail!("that file is being written, not read");
        }
        let meta =
            std::fs::symlink_metadata(&grant.path).map_err(|e| anyhow!("{}: {e}", grant.name))?;
        if !meta.is_file() {
            bail!("{} is no longer a plain file", grant.name);
        }
        let mut file =
            std::fs::File::open(&grant.path).map_err(|e| anyhow!("{}: {e}", grant.name))?;
        file.seek(SeekFrom::Start(offset))?;
        let mut bytes = Vec::new();
        file.take(length.min(MAX_READ) as u64)
            .read_to_end(&mut bytes)
            .map_err(|e| anyhow!("{}: {e}", grant.name))?;
        Ok(bytes)
    }

    /// The user said where a file is to be kept: `path`, in a folder that
    /// exists. Its bytes go beside it (`.<name>.part`) until it is whole.
    pub fn grant_save(&mut self, app: &str, path: &Path) -> Result<Picked> {
        let name = name_of(path)?;
        let folder = match path
            .parent()
            .filter(|parent| !parent.as_os_str().is_empty())
        {
            Some(parent) => {
                std::fs::canonicalize(parent).map_err(|e| anyhow!("{}: {e}", parent.display()))?
            }
            None => std::env::current_dir()?,
        };
        let path = folder.join(&name);
        if path.is_dir() {
            bail!("{} is a folder", path.display());
        }
        let part = folder.join(format!(".{name}.part"));
        std::fs::File::create(&part).map_err(|e| anyhow!("{}: {e}", part.display()))?;
        Ok(self.add(
            app,
            Grant {
                path,
                name: name.clone(),
                rel: name,
                size: 0,
                part: Some(part),
            },
        ))
    }

    pub fn write(&mut self, app: &str, handle: u64, offset: u64, bytes: &[u8]) -> Result<()> {
        if bytes.len() > MAX_READ as usize {
            bail!("at most {MAX_READ} bytes at a time");
        }
        let grant = self
            .by_app
            .get_mut(app)
            .and_then(|grants| grants.get_mut(&handle))
            .ok_or_else(|| anyhow!("that is not a file you chose for this app"))?;
        let Some(part) = &grant.part else {
            bail!("that file was chosen to be read, not written")
        };
        let mut file = std::fs::OpenOptions::new()
            .write(true)
            .open(part)
            .map_err(|e| anyhow!("{}: {e}", grant.name))?;
        file.seek(SeekFrom::Start(offset))?;
        file.write_all(bytes)
            .map_err(|e| anyhow!("{}: {e}", grant.name))?;
        grant.size = grant.size.max(offset + bytes.len() as u64);
        Ok(())
    }

    /// The file is whole: it takes its name, and the handle is over.
    pub fn finish(&mut self, app: &str, handle: u64) -> Result<()> {
        let grant = self.of(app, handle)?;
        let Some(part) = &grant.part else {
            bail!("that file was chosen to be read, not written")
        };
        std::fs::rename(part, &grant.path).map_err(|e| anyhow!("{}: {e}", grant.name))?;
        self.by_app
            .get_mut(app)
            .map(|grants| grants.remove(&handle));
        Ok(())
    }
}

// ---------------------------------------------------------------------
// The chooser

/// What is being chosen.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Mode {
    Open {
        files: bool,
        folders: bool,
        multiple: bool,
    },
    /// Where a file is to be kept, and under which name.
    Save,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct Item {
    name: String,
    dir: bool,
    size: u64,
}

#[derive(Debug, PartialEq, Eq)]
pub enum Step {
    Stay,
    Cancel,
    Done(Vec<PathBuf>),
}

/// clpsi's own chooser of files: a directory at a time, moved through
/// with the keys; what is typed filters the list, or is a path (`~`, `/`,
/// `./`), which Tab completes; Space marks, Enter takes.
pub struct Picker {
    pub mode: Mode,
    /// The app's words for what this is for.
    pub title: String,
    pub dir: PathBuf,
    items: Vec<Item>,
    /// Names that begin with `.` are shown.
    pub hidden: bool,
    input: String,
    at: usize,
    chosen: BTreeSet<PathBuf>,
    message: String,
    /// Save: a file that is there was named once already.
    replace: Option<PathBuf>,
    /// Save: the name proposed.
    suggested: String,
}

pub fn human(bytes: u64) -> String {
    const UNITS: [&str; 4] = ["KB", "MB", "GB", "TB"];
    if bytes < 1024 {
        return format!("{bytes} B");
    }
    let mut value = bytes as f64 / 1024.0;
    let mut unit = 0;
    while value >= 1024.0 && unit + 1 < UNITS.len() {
        value /= 1024.0;
        unit += 1;
    }
    format!("{value:.1} {}", UNITS[unit])
}

fn home() -> PathBuf {
    PathBuf::from(std::env::var_os("HOME").unwrap_or_default())
}

/// A path as it is shown: the user's home as `~`.
fn shown(path: &Path) -> String {
    match path.strip_prefix(home()) {
        Ok(rest) if !home().as_os_str().is_empty() => {
            Path::new("~").join(rest).display().to_string()
        }
        _ => path.display().to_string(),
    }
}

fn list(dir: &Path) -> Result<Vec<Item>> {
    let mut items = Vec::new();
    for entry in std::fs::read_dir(dir).map_err(|e| anyhow!("{}: {e}", shown(dir)))? {
        let Ok(entry) = entry else { continue };
        let Some(name) = entry.file_name().to_str().map(str::to_string) else {
            continue;
        };
        // (A link is shown as what it leads to: the user is the one who goes there.)
        let Ok(meta) = std::fs::metadata(entry.path()) else {
            continue;
        };
        if meta.is_dir() || meta.is_file() {
            items.push(Item {
                name,
                dir: meta.is_dir(),
                size: if meta.is_dir() { 0 } else { meta.len() },
            });
        }
    }
    items.sort_by(|a, b| {
        b.dir
            .cmp(&a.dir)
            .then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
            .then_with(|| a.name.cmp(&b.name))
    });
    Ok(items)
}

impl Picker {
    /// `start`: where it opens (a directory that is not there: the home).
    /// `name`: for [`Mode::Save`], the name proposed.
    pub fn new(mode: Mode, title: &str, start: &Path, name: &str) -> Picker {
        let mut picker = Picker {
            mode,
            title: title.to_string(),
            dir: PathBuf::new(),
            items: Vec::new(),
            hidden: false,
            input: String::new(),
            at: 0,
            chosen: BTreeSet::new(),
            message: String::new(),
            replace: None,
            suggested: String::new(),
        };
        if !picker.go(start) && !picker.go(&home()) {
            picker.go(Path::new("/"));
        }
        if picker.mode == Mode::Save {
            // (The proposal is an app's: only a name is taken from it.)
            picker.suggested = Path::new(name)
                .file_name()
                .and_then(|n| n.to_str())
                .unwrap_or("download")
                .to_string();
            picker.input = picker.suggested.clone();
        }
        picker
    }

    fn go(&mut self, dir: &Path) -> bool {
        let read = std::fs::canonicalize(dir)
            .map_err(|e| anyhow!("{}: {e}", shown(dir)))
            .and_then(|dir| list(&dir).map(|items| (dir, items)));
        match read {
            Ok((dir, items)) => {
                self.dir = dir;
                self.items = items;
                self.at = 0;
                self.message.clear();
                true
            }
            Err(error) => {
                self.message = format!("{error:#}");
                false
            }
        }
    }

    fn save(&self) -> bool {
        self.mode == Mode::Save
    }

    /// What is typed is a path (and not a filter of the list).
    fn typed_path(&self) -> bool {
        self.input.starts_with('~')
            || self.input.contains('/')
            || self.input == "."
            || self.input == ".."
    }

    /// What is typed, as a path: `~` the home, anything else from the directory shown.
    fn typed(&self) -> PathBuf {
        if self.input == "~" {
            return home();
        }
        match self.input.strip_prefix("~/") {
            Some(rest) => home().join(rest),
            None => self.dir.join(&self.input),
        }
    }

    /// The rows shown: in a chooser of folders, first the directory
    /// itself (`.`); then its entries, those the filter leaves.
    fn rows(&self) -> Vec<Item> {
        let filter = if self.save() || self.typed_path() {
            String::new()
        } else {
            self.input.to_lowercase()
        };
        let mut rows = Vec::new();
        if matches!(self.mode, Mode::Open { folders: true, .. }) && filter.is_empty() {
            rows.push(Item {
                name: ".".to_string(),
                dir: true,
                size: 0,
            });
        }
        rows.extend(
            self.items
                .iter()
                .filter(|item| {
                    self.hidden
                        || !item.name.starts_with('.')
                        || (!filter.is_empty() && filter.starts_with('.'))
                })
                .filter(|item| filter.is_empty() || item.name.to_lowercase().contains(&filter))
                .cloned(),
        );
        rows
    }

    fn path_of(&self, item: &Item) -> PathBuf {
        if item.name == "." {
            self.dir.clone()
        } else {
            self.dir.join(&item.name)
        }
    }

    /// Tab: what is typed is completed as far as the names there agree.
    fn complete(&mut self) {
        let (dir_text, prefix) = match self.input.rfind('/') {
            Some(at) => (
                self.input[..=at].to_string(),
                self.input[at + 1..].to_string(),
            ),
            None if self.input == "~" => {
                self.input = "~/".to_string();
                return;
            }
            None => (String::new(), self.input.clone()),
        };
        let dir = match dir_text.strip_prefix("~/") {
            Some(rest) => home().join(rest),
            None if dir_text.is_empty() => self.dir.clone(),
            None => self.dir.join(&dir_text),
        };
        let Ok(items) = list(&dir) else {
            self.message = format!("no folder {dir_text}");
            return;
        };
        let matches: Vec<&Item> = items
            .iter()
            .filter(|item| {
                item.name.starts_with(&prefix)
                    && (self.hidden || prefix.starts_with('.') || !item.name.starts_with('.'))
            })
            .collect();
        match matches.as_slice() {
            [] => self.message = format!("nothing begins with {prefix}"),
            [one] => {
                self.input = format!("{dir_text}{}{}", one.name, if one.dir { "/" } else { "" });
                self.message.clear();
            }
            many => {
                let mut common: Vec<char> = many[0].name.chars().collect();
                for item in &many[1..] {
                    let same = common
                        .iter()
                        .zip(item.name.chars())
                        .take_while(|(a, b)| **a == *b)
                        .count();
                    common.truncate(same);
                }
                self.input = format!("{dir_text}{}", common.into_iter().collect::<String>());
                let names: Vec<&str> = many.iter().take(6).map(|item| item.name.as_str()).collect();
                self.message = format!(
                    "{}{}",
                    names.join("  "),
                    if many.len() > 6 { "  …" } else { "" }
                );
            }
        }
    }

    fn may_choose(&self, item: &Item) -> bool {
        match &self.mode {
            Mode::Open { files, folders, .. } => (item.dir && *folders) || (!item.dir && *files),
            Mode::Save => false,
        }
    }

    fn toggle(&mut self, item: &Item) {
        if !self.may_choose(item) {
            self.message = if item.dir {
                "a file is asked for, not a folder (→ opens it)".to_string()
            } else {
                "a folder is asked for".to_string()
            };
            return;
        }
        let path = self.path_of(item);
        if !self.chosen.remove(&path) {
            if !matches!(self.mode, Mode::Open { multiple: true, .. }) {
                self.chosen.clear();
            }
            self.chosen.insert(path);
        }
        self.message.clear();
    }

    fn enter(&mut self) -> Step {
        if self.save() {
            if self.input.is_empty() {
                self.message = "a name for the file".to_string();
                return Step::Stay;
            }
            let target = self.typed();
            if target.is_dir() {
                if self.go(&target) {
                    self.input = self.suggested.clone();
                }
                return Step::Stay;
            }
            if !target.parent().is_some_and(Path::is_dir) {
                self.message = "there is no such folder".to_string();
                return Step::Stay;
            }
            if target.exists() && self.replace.as_ref() != Some(&target) {
                self.message = format!(
                    "{} is there already: Enter once more replaces it",
                    shown(&target)
                );
                self.replace = Some(target);
                return Step::Stay;
            }
            return Step::Done(vec![target]);
        }
        if self.typed_path() {
            let target = self.typed();
            if target.is_dir() {
                if self.go(&target) {
                    self.input.clear();
                }
                return Step::Stay;
            }
            if target.is_file() {
                let item = Item {
                    name: String::new(),
                    dir: false,
                    size: 0,
                };
                if !self.may_choose(&item) {
                    self.message = "a folder is asked for".to_string();
                    return Step::Stay;
                }
                let mut all: Vec<PathBuf> = self.chosen.iter().cloned().collect();
                if !all.contains(&target) {
                    all.push(target);
                }
                return Step::Done(all);
            }
            self.message = format!("there is no {}", self.input);
            return Step::Stay;
        }
        if !self.chosen.is_empty() {
            return Step::Done(self.chosen.iter().cloned().collect());
        }
        let rows = self.rows();
        let Some(item) = rows.get(self.at) else {
            return Step::Stay;
        };
        if item.dir && item.name != "." {
            let dir = self.path_of(item);
            if self.go(&dir) {
                self.input.clear();
            }
            return Step::Stay;
        }
        if !self.may_choose(item) {
            self.message = "a folder is asked for: Space marks one, Enter takes it".to_string();
            return Step::Stay;
        }
        Step::Done(vec![self.path_of(item)])
    }

    pub fn key(&mut self, key: &Key) -> Step {
        let rows = self.rows();
        let last = rows.len().saturating_sub(1);
        let code = key.code.as_str();
        if key.ctrl {
            match code.to_ascii_lowercase().as_str() {
                "t" => {
                    self.hidden = !self.hidden;
                    self.at = 0;
                }
                "u" => self.input.clear(),
                _ => {}
            }
            return Step::Stay;
        }
        match code {
            "Esc" if !self.input.is_empty() && !self.save() => {
                self.input.clear();
                self.at = 0;
            }
            "Esc" => return Step::Cancel,
            "Up" => self.at = self.at.saturating_sub(1),
            "Down" => self.at = (self.at + 1).min(last),
            "PageUp" => self.at = self.at.saturating_sub(10),
            "PageDown" => self.at = (self.at + 10).min(last),
            "Home" => self.at = 0,
            "End" => self.at = last,
            "Right" => {
                if let Some(item) = rows
                    .get(self.at)
                    .filter(|item| item.dir && item.name != ".")
                {
                    let dir = self.path_of(item);
                    if self.go(&dir) && !self.save() {
                        self.input.clear();
                    }
                }
            }
            "Left" => {
                if let Some(parent) = self.dir.parent().map(Path::to_path_buf) {
                    let from = self
                        .dir
                        .file_name()
                        .and_then(|n| n.to_str())
                        .map(str::to_string);
                    if self.go(&parent) {
                        if !self.save() {
                            self.input.clear();
                        }
                        // On the folder it came out of.
                        let rows = self.rows();
                        self.at = rows
                            .iter()
                            .position(|item| Some(&item.name) == from.as_ref())
                            .unwrap_or(0);
                    }
                }
            }
            "Tab" => self.complete(),
            "Enter" => return self.enter(),
            "Backspace" => {
                self.input.pop();
                self.at = 0;
                self.replace = None;
            }
            " " if !self.save() && !self.typed_path() => {
                if let Some(item) = rows.get(self.at) {
                    self.toggle(item);
                }
            }
            // A row that was pointed at: it is gone to; pointed at again, taken.
            row if row.starts_with("row:") => {
                if let Ok(row) = row[4..].parse::<usize>() {
                    if row == self.at && row <= last {
                        return self.enter();
                    }
                    self.at = row.min(last);
                }
            }
            c if c.chars().count() == 1 && !key.alt => {
                self.input.push_str(c);
                self.at = 0;
                self.replace = None;
                self.message.clear();
            }
            _ => {}
        }
        Step::Stay
    }

    /// The keys, for clpsi's bar.
    pub fn hint(&self) -> &'static str {
        match &self.mode {
            Mode::Save => "↑↓ → ← folders   type the name (Tab completes a path)   Enter keep it here   Esc cancel",
            Mode::Open { .. } => "↑↓ move  → open  ← up  type: filter or path (Tab)  Space mark  Enter take  ^T hidden  Esc cancel",
        }
    }

    /// The chooser, as a frame for the view's region.
    pub fn frame(&self, cols: u16, rows: u16) -> term::Frame {
        let mut runs = Vec::new();
        let mut hits = Vec::new();
        let width = cols.saturating_sub(4) as usize;
        let cut = |text: &str, room: usize| -> String {
            if text.chars().count() > room {
                text.chars()
                    .take(room.saturating_sub(1))
                    .chain(std::iter::once('…'))
                    .collect()
            } else {
                text.to_string()
            }
        };
        let mut line = |y: u16, text: String, fg: term::Color, style: u16| {
            if y < rows {
                runs.push(term::Run {
                    x: 2,
                    y,
                    text: cut(&text, width),
                    fg,
                    bg: 0,
                    style,
                });
            }
        };
        let what = match &self.mode {
            Mode::Save => "Keep a file on this computer",
            Mode::Open { files: false, .. } => "Choose a folder of this computer",
            Mode::Open { multiple: true, .. } => "Choose files of this computer",
            Mode::Open { .. } => "Choose a file of this computer",
        };
        line(
            0,
            if self.title.is_empty() {
                what.to_string()
            } else {
                format!("{what}   ·   {}", self.title)
            },
            15,
            term::style::BOLD,
        );
        // (A long path keeps its end: where the user is.)
        let place = shown(&self.dir);
        let room = width.saturating_sub(4);
        let place = if place.chars().count() > room {
            format!(
                "…{}",
                place
                    .chars()
                    .skip(place.chars().count() + 1 - room)
                    .collect::<String>()
            )
        } else {
            place
        };
        line(1, format!("In  {place}"), 7, 0);
        let label = if self.save() {
            "Name"
        } else if self.typed_path() {
            "Path"
        } else {
            "Filter"
        };
        line(2, format!("{label}  {}", self.input), 0, 0);
        let cursor = Some((
            2 + label.chars().count() as u16 + 2 + self.input.chars().count() as u16,
            2,
        ))
        .filter(|(x, y)| *x < cols && *y < rows);
        let list = self.rows();
        let first_row = 4u16;
        let room = rows.saturating_sub(first_row + 2) as usize;
        let top = if room == 0 {
            0
        } else {
            self.at.saturating_sub(room - 1)
        };
        if list.is_empty() {
            line(
                first_row,
                "nothing here (^T shows hidden names)".to_string(),
                9,
                0,
            );
        }
        for (i, item) in list.iter().enumerate().skip(top).take(room) {
            let y = first_row + (i - top) as u16;
            let path = self.path_of(item);
            let mark = match (self.may_choose(item), self.chosen.contains(&path)) {
                (true, true) => "[x]",
                (true, false) => "[ ]",
                (false, _) => "   ",
            };
            let name = match item.name.as_str() {
                "." => "this folder, whole".to_string(),
                name if item.dir => format!("{name}/"),
                name => name.to_string(),
            };
            let size = if item.dir {
                "folder".to_string()
            } else {
                human(item.size)
            };
            let name_room = width.saturating_sub(18);
            let text = format!(
                "{} {mark} {:<name_room$} {size:>10}",
                if i == self.at { "▸" } else { " " },
                cut(&name, name_room)
            );
            let dim = self.save() && !item.dir;
            line(
                y,
                text,
                if dim {
                    9
                } else if item.dir {
                    13
                } else {
                    0
                },
                if i == self.at { term::style::BOLD } else { 0 },
            );
            hits.push(term::Hit {
                x: 0,
                y,
                cols,
                rows: 1,
                key: format!("row:{i}"),
            });
        }
        if list.len() > top + room && room > 0 {
            line(
                first_row + room as u16,
                format!("… {} more", list.len() - top - room),
                9,
                0,
            );
        }
        let status = if !self.message.is_empty() {
            self.message.clone()
        } else if self.save() {
            format!("Enter keeps it as {}", shown(&self.typed()))
        } else if self.chosen.is_empty() {
            "Nothing is marked: Enter takes the one the arrow is on.".to_string()
        } else {
            format!(
                "{} marked: Enter takes {}.",
                self.chosen.len(),
                if self.chosen.len() == 1 { "it" } else { "them" }
            )
        };
        line(
            rows.saturating_sub(1),
            status,
            if self.message.is_empty() { 11 } else { 12 },
            0,
        );
        term::Frame {
            cols,
            rows,
            runs,
            cursor,
            hits: Some(hits),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A directory of this test's own, removed with it:
    /// `a.txt` (3 bytes), `b.bin`, `.secret`, `site/index.html`,
    /// `site/css/main.css`, `site/.git/config`, `shots/one.png`, `shots/two.png`.
    struct Tree(PathBuf);
    impl Tree {
        fn new(tag: &str) -> Tree {
            let dir =
                std::env::temp_dir().join(format!("clpsi-files-test-{}-{tag}", std::process::id()));
            let _ = std::fs::remove_dir_all(&dir);
            for folder in ["site/css", "site/.git", "shots"] {
                std::fs::create_dir_all(dir.join(folder)).unwrap();
            }
            for (file, bytes) in [
                ("a.txt", "abc"),
                ("b.bin", "0123456789"),
                (".secret", "s"),
                ("site/index.html", "<p>"),
                ("site/css/main.css", "p{}"),
                ("site/.git/config", "x"),
                ("shots/one.png", "1"),
                ("shots/two.png", "22"),
            ] {
                std::fs::write(dir.join(file), bytes).unwrap();
            }
            Tree(std::fs::canonicalize(&dir).unwrap())
        }
        fn path(&self, below: &str) -> PathBuf {
            self.0.join(below)
        }
    }
    impl Drop for Tree {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    fn files(multiple: bool) -> Mode {
        Mode::Open {
            files: true,
            folders: true,
            multiple,
        }
    }

    fn press(picker: &mut Picker, keys: &[&str]) -> Step {
        let mut step = Step::Stay;
        for code in keys {
            step = picker.key(&Key {
                code: code.to_string(),
                ctrl: false,
                alt: false,
            });
        }
        step
    }

    fn typing(picker: &mut Picker, text: &str) {
        for c in text.chars() {
            picker.key(&Key {
                code: c.to_string(),
                ctrl: false,
                alt: false,
            });
        }
    }

    fn screen(picker: &Picker) -> String {
        let frame = picker.frame(70, 16);
        let mut rows = vec![vec![' '; 70]; 16];
        for run in &frame.runs {
            for (i, ch) in run.text.chars().enumerate() {
                if let Some(cell) = rows[run.y as usize].get_mut(run.x as usize + i) {
                    *cell = ch;
                }
            }
        }
        rows.into_iter()
            .map(|r| r.into_iter().collect::<String>().trim_end().to_string())
            .collect::<Vec<_>>()
            .join("\n")
    }

    fn names(picker: &Picker) -> Vec<String> {
        picker.rows().into_iter().map(|item| item.name).collect()
    }

    #[test]
    fn a_directory_is_listed_folders_first_with_sizes_and_without_hidden_names_until_asked() {
        let tree = Tree::new("list");
        let mut picker = Picker::new(files(true), "Add files to site", &tree.0, "");
        assert_eq!(names(&picker), [".", "shots", "site", "a.txt", "b.bin"]);
        let text = screen(&picker);
        assert!(
            text.contains("Choose files of this computer   ·   Add files to site"),
            "{text}"
        );
        assert!(
            text.contains("[ ] a.txt")
                && text.contains("3 B")
                && text.contains("[ ] site/")
                && text.contains("folder"),
            "{text}"
        );
        assert!(!text.contains(".secret"));
        picker.key(&Key {
            code: "t".into(),
            ctrl: true,
            alt: false,
        });
        assert_eq!(
            names(&picker),
            [".", "shots", "site", ".secret", "a.txt", "b.bin"]
        );
    }

    #[test]
    fn the_keys_go_through_folders_and_enter_takes_the_file_the_arrow_is_on() {
        let tree = Tree::new("move");
        let mut picker = Picker::new(files(true), "", &tree.0, "");
        // Down to `site`, into it, into `css`.
        assert_eq!(press(&mut picker, &["Down", "Down", "Right"]), Step::Stay);
        assert_eq!(picker.dir, tree.path("site"));
        assert_eq!(names(&picker), [".", "css", "index.html"]);
        // Enter on a folder opens it; Left comes back out, onto it.
        press(&mut picker, &["Down", "Enter"]);
        assert_eq!(picker.dir, tree.path("site/css"));
        press(&mut picker, &["Left"]);
        assert_eq!(
            (picker.dir.clone(), picker.rows()[picker.at].name.as_str()),
            (tree.path("site"), "css")
        );
        assert_eq!(
            press(&mut picker, &["Down", "Enter"]),
            Step::Done(vec![tree.path("site/index.html")])
        );
        // Esc: nothing is chosen.
        assert_eq!(press(&mut picker, &["Esc"]), Step::Cancel);
    }

    #[test]
    fn what_is_typed_filters_the_list_and_esc_clears_it() {
        let tree = Tree::new("filter");
        let mut picker = Picker::new(files(true), "", &tree.0, "");
        typing(&mut picker, "S");
        // (Not case sensitive; anywhere in the name.)
        assert_eq!(names(&picker), ["shots", "site"]);
        typing(&mut picker, "i");
        assert_eq!(names(&picker), ["site"]);
        assert!(screen(&picker).contains("Filter  Si"));
        assert_eq!(press(&mut picker, &["Esc"]), Step::Stay);
        assert_eq!(names(&picker).len(), 5);
        // A filter that begins with a dot shows the hidden names it fits.
        typing(&mut picker, ".se");
        assert_eq!(names(&picker), [".secret"]);
    }

    #[test]
    fn tab_completes_a_typed_path_and_the_home_is_a_tilde() {
        let tree = Tree::new("tab");
        let mut picker = Picker::new(files(true), "", &tree.0, "");
        typing(&mut picker, "si");
        press(&mut picker, &["Tab"]);
        assert_eq!(picker.input, "site/");
        typing(&mut picker, "c");
        press(&mut picker, &["Tab"]);
        assert_eq!(picker.input, "site/css/");
        typing(&mut picker, "m");
        press(&mut picker, &["Tab"]);
        assert_eq!(picker.input, "site/css/main.css");
        assert!(screen(&picker).contains("Path  site/css/main.css"));
        assert_eq!(
            press(&mut picker, &["Enter"]),
            Step::Done(vec![tree.path("site/css/main.css")])
        );
        // Several begin so: as far as they agree, and they are named.
        let mut picker = Picker::new(files(true), "", &tree.0, "");
        typing(&mut picker, "s");
        press(&mut picker, &["Tab"]);
        assert_eq!(
            (picker.input.as_str(), picker.message.as_str()),
            ("s", "shots  site")
        );
        // A typed folder is gone to; `~` is the home.
        typing(&mut picker, "hots/");
        press(&mut picker, &["Enter"]);
        assert_eq!(
            (picker.dir.clone(), picker.input.as_str()),
            (tree.path("shots"), "")
        );
        std::env::set_var("HOME", &tree.0);
        typing(&mut picker, "~");
        press(&mut picker, &["Tab"]);
        typing(&mut picker, "a.");
        press(&mut picker, &["Tab"]);
        assert_eq!(picker.input, "~/a.txt");
        assert_eq!(
            press(&mut picker, &["Enter"]),
            Step::Done(vec![tree.path("a.txt")])
        );
    }

    #[test]
    fn space_marks_several_across_folders_and_a_whole_folder_and_enter_takes_them() {
        let tree = Tree::new("mark");
        let mut picker = Picker::new(files(true), "", &tree.0, "");
        // `shots` whole, then `a.txt`, then a file inside `site`.
        press(&mut picker, &["Down", " ", "Down", "Down", " "]);
        assert!(
            screen(&picker).contains("[x] shots/")
                && screen(&picker).contains("[x] a.txt")
                && screen(&picker).contains("2 marked")
        );
        press(&mut picker, &["Up", "Right", "Down", "Down", " "]);
        assert_eq!(
            press(&mut picker, &["Enter"]),
            Step::Done(vec![
                tree.path("a.txt"),
                tree.path("shots"),
                tree.path("site/index.html")
            ])
        );
        // Marked again: unmarked. One at a time where only one is asked for.
        let mut picker = Picker::new(files(false), "", &tree.0, "");
        press(&mut picker, &["Down", " ", "Down", " "]);
        assert_eq!(
            picker.chosen.iter().cloned().collect::<Vec<_>>(),
            [tree.path("site")]
        );
        press(&mut picker, &[" "]);
        assert!(picker.chosen.is_empty());
        // A chooser of a folder does not take a file; the directory shown can be taken whole.
        let mut picker = Picker::new(
            Mode::Open {
                files: false,
                folders: true,
                multiple: false,
            },
            "",
            &tree.path("site"),
            "",
        );
        assert_eq!(press(&mut picker, &["Down", "Down", " "]), Step::Stay);
        assert!(picker.chosen.is_empty() && picker.message.contains("folder"));
        assert_eq!(
            press(&mut picker, &["Home", "Enter"]),
            Step::Done(vec![tree.path("site")])
        );
    }

    #[test]
    fn where_a_file_is_kept_is_a_folder_and_a_name_and_a_file_that_is_there_is_asked_about() {
        let tree = Tree::new("save");
        let mut picker = Picker::new(Mode::Save, "", &tree.0, "../../etc/report.pdf");
        // (Of an app's proposal only the name is taken.)
        assert_eq!(picker.input, "report.pdf");
        press(&mut picker, &["Down", "Right"]);
        assert_eq!(picker.dir, tree.path("site"));
        assert_eq!(
            press(&mut picker, &["Enter"]),
            Step::Done(vec![tree.path("site/report.pdf")])
        );
        let mut picker = Picker::new(Mode::Save, "", &tree.0, "a.txt");
        assert_eq!(press(&mut picker, &["Enter"]), Step::Stay);
        assert!(picker.message.contains("is there already"));
        assert_eq!(
            press(&mut picker, &["Enter"]),
            Step::Done(vec![tree.path("a.txt")])
        );
    }

    #[test]
    fn an_app_reads_only_what_the_user_chose_for_it_and_a_folders_files_without_links_or_hidden_names(
    ) {
        let tree = Tree::new("grants");
        // A link out of the chosen folder, to a file that was not chosen.
        std::os::unix::fs::symlink(tree.path("a.txt"), tree.path("site/escape.txt")).unwrap();
        std::os::unix::fs::symlink(tree.path("shots"), tree.path("site/more")).unwrap();
        let mut grants = Grants::default();
        let picked = grants
            .grant(
                "ipfs",
                &[tree.path("b.bin"), tree.path("site")],
                true,
                true,
                false,
            )
            .unwrap();
        let paths: Vec<(&str, u64)> = picked.iter().map(|p| (p.path.as_str(), p.size)).collect();
        assert_eq!(
            paths,
            [
                ("b.bin", 10),
                ("site/css/main.css", 3),
                ("site/index.html", 3)
            ]
        );
        // In pieces, and no further than the file.
        let b = picked[0].handle;
        assert_eq!(grants.read("ipfs", b, 0, 4).unwrap(), b"0123");
        assert_eq!(grants.read("ipfs", b, 8, 100).unwrap(), b"89");
        assert_eq!(grants.read("ipfs", b, 50, 4).unwrap(), b"");
        assert_eq!(grants.info("ipfs", b).unwrap(), picked[0]);
        // A number nobody was given, and this app's number said by another app: refused.
        for (app, handle) in [("ipfs", b + 1000), ("ipfs", 0), ("shop", b)] {
            let refused = grants.read(app, handle, 0, 4).unwrap_err().to_string();
            assert_eq!(refused, "that is not a file you chose for this app");
            assert!(
                grants.info(app, handle).is_err()
                    && grants.write(app, handle, 0, b"x").is_err()
                    && grants.finish(app, handle).is_err()
            );
        }
        // What was chosen to be read is not written.
        assert!(grants
            .write("ipfs", b, 0, b"x")
            .unwrap_err()
            .to_string()
            .contains("to be read"));
        assert_eq!(std::fs::read(tree.path("b.bin")).unwrap(), b"0123456789");
        // A link put where a chosen file was is not followed.
        std::fs::remove_file(tree.path("b.bin")).unwrap();
        std::os::unix::fs::symlink(tree.path(".secret"), tree.path("b.bin")).unwrap();
        assert!(grants
            .read("ipfs", b, 0, 4)
            .unwrap_err()
            .to_string()
            .contains("no longer a plain file"));
        // What the plugin asked for is what can be chosen.
        assert!(grants
            .grant("ipfs", &[tree.path("site")], true, false, false)
            .unwrap_err()
            .to_string()
            .contains("is a folder"));
        assert!(grants
            .grant("ipfs", &[tree.path("a.txt")], false, true, false)
            .unwrap_err()
            .to_string()
            .contains("is a file"));
        // With hidden names shown, a chosen folder has them.
        let all = grants
            .grant("ipfs", &[tree.path("site")], true, true, true)
            .unwrap();
        assert!(all.iter().any(|p| p.path == "site/.git/config"));
    }

    #[test]
    fn a_file_is_kept_in_pieces_under_a_part_name_until_it_is_whole() {
        let tree = Tree::new("keep");
        let mut grants = Grants::default();
        let kept = grants
            .grant_save("ipfs", &tree.path("shots/new.bin"))
            .unwrap();
        assert_eq!(
            (kept.name.as_str(), kept.path.as_str()),
            ("new.bin", "new.bin")
        );
        grants.write("ipfs", kept.handle, 0, b"hello ").unwrap();
        grants.write("ipfs", kept.handle, 6, b"world").unwrap();
        assert!(!tree.path("shots/new.bin").exists() && tree.path("shots/.new.bin.part").exists());
        // Another app cannot write it, and it cannot be read back by its handle.
        assert!(grants.write("shop", kept.handle, 0, b"x").is_err());
        assert!(grants.read("ipfs", kept.handle, 0, 4).is_err());
        grants.finish("ipfs", kept.handle).unwrap();
        assert_eq!(
            std::fs::read(tree.path("shots/new.bin")).unwrap(),
            b"hello world"
        );
        assert!(!tree.path("shots/.new.bin.part").exists());
        // The handle is over.
        assert!(grants.write("ipfs", kept.handle, 0, b"x").is_err());
        // A folder that is not there: nothing is made.
        assert!(grants
            .grant_save("ipfs", &tree.path("nowhere/x.bin"))
            .is_err());
    }
}
