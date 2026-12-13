//! The node's config file: reading it as options, and editing it in place
//! (`libraries/psibase/native/src/ConfigFile.cpp`). A statement-for-statement
//! port: the file a node rewrites has to be the file the C++ node would
//! have written, so every rule below is the C++ rule, including the ones
//! that look accidental (they are listed in `NOTES.md`).
//!
//! The format is the INI dialect of `boost::program_options` with
//! additions:
//!
//! ```text
//! # comment
//! key = value            # trailing comment
//! key = "a # b"          # '#' inside double quotes is not a comment
//! key = a\ \"b\" $HOME   # backslash escapes; $NAME is the environment variable
//! [section]              # following keys are section.key
//! # key = value          # a disabled key: where the editor puts it back
//! ```
//!
//! A value is "expanded" (quotes removed, escapes taken, variables
//! substituted, trailing comment removed) unless
//! [`ConfigFileOptions::expand_value`] says no for its key; psinode says no
//! for keys that end in `.command`, which are shell commands.
//!
//! Lines are bytes: nothing here needs them to be UTF-8, and a file that is
//! not is written back as it was.

use std::collections::BTreeMap;

/// C++ `ConfigFileOptions`
#[derive(Clone, Copy)]
pub struct ConfigFileOptions {
    /// If this returns true, double quotes, escape sequences, comments and
    /// environment variables in the value are processed.
    pub expand_value: fn(&str) -> bool,
    pub allow_unregistered: bool,
}

impl Default for ConfigFileOptions {
    fn default() -> Self {
        ConfigFileOptions {
            expand_value: |_| true,
            allow_unregistered: false,
        }
    }
}

const WS: &[u8] = b" \t\r\n";

fn trim(s: &[u8]) -> &[u8] {
    let Some(start) = s.iter().position(|c| !WS.contains(c)) else {
        return b"";
    };
    let end = s.iter().rposition(|c| !WS.contains(c)).unwrap() + 1;
    &s[start..end]
}

fn trim_line(s: &[u8]) -> &[u8] {
    match s.iter().position(|&c| c == b'#') {
        Some(comment_start) => trim(&s[..comment_start]),
        None => trim(s),
    }
}

fn is_section(line: &[u8]) -> bool {
    let line = trim_line(line);
    !line.is_empty() && line[0] == b'[' && line[line.len() - 1] == b']'
}

fn parse_section(line: &[u8]) -> &[u8] {
    let line = trim_line(line);
    // "[" alone is a section line too (front and back are the same
    // character); the C++ takes substr(1, size - 2) of it, which is empty.
    let mut line = if line.len() >= 2 {
        &line[1..line.len() - 1]
    } else {
        &line[line.len()..]
    };
    if line.ends_with(b".") {
        line = &line[..line.len() - 1];
    }
    line
}

fn trim_comment(line: &[u8]) -> &[u8] {
    let mut quoted = false;
    let mut comment = line.len();
    let mut i = 0;
    while i < line.len() {
        if line[i] == b'"' {
            quoted = !quoted;
        } else if line[i] == b'\\' {
            i += 1;
        } else if !quoted && line[i] == b'#' {
            comment = i;
            break;
        }
        i += 1;
    }
    trim(&line[..comment])
}

/// - removes comments
/// - removes leading and trailing whitespace
/// - removes "
/// - evaluates \ escapes
/// - expands $VAR
fn expand(s: &[u8]) -> Vec<u8> {
    let s = trim_comment(s);
    let mut result = Vec::new();
    let mut i = 0;
    while i < s.len() {
        if s[i] == b'"' {
            // dropped
        } else if s[i] == b'\\' {
            i += 1;
            if i == s.len() {
                break;
            }
            if s[i] == b'n' {
                result.push(b'\n');
            } else {
                result.push(s[i]);
            }
        } else if s[i] == b'$' {
            let mut name = Vec::new();
            let mut j = i + 1;
            while j < s.len() {
                if !s[j].is_ascii_alphanumeric() && s[j] != b'_' {
                    break;
                }
                name.push(s[j]);
                i = j;
                j += 1;
            }
            if name.is_empty() {
                result.push(b'$');
            } else if let Some(value) = std::env::var_os(String::from_utf8_lossy(&name).as_ref()) {
                result.extend_from_slice(os_bytes(&value));
            }
        } else {
            result.push(s[i]);
        }
        i += 1;
    }
    result
}

#[cfg(unix)]
fn os_bytes(value: &std::ffi::OsStr) -> &[u8] {
    use std::os::unix::ffi::OsStrExt;
    value.as_bytes()
}

fn eval(cfg: &ConfigFileOptions, key: &[u8], value: &[u8]) -> Vec<u8> {
    if (cfg.expand_value)(&String::from_utf8_lossy(key)) {
        expand(value)
    } else {
        value.to_vec()
    }
}

fn escape(s: &[u8]) -> Vec<u8> {
    let mut result = Vec::with_capacity(s.len());
    for &ch in s {
        if ch == b'\n' {
            result.extend_from_slice(b"\\n");
        } else {
            if b"\\\"$#".contains(&ch) {
                result.push(b'\\');
            }
            result.push(ch);
        }
    }
    result
}

fn full_key(section: &[u8], key: &[u8]) -> Vec<u8> {
    if section.is_empty() {
        key.to_vec()
    } else {
        [section, b".", key].concat()
    }
}

fn edit_line(opts: &ConfigFileOptions, section: &[u8], key: &[u8], value: &[u8]) -> Vec<u8> {
    let mut result = key.to_vec();
    result.extend_from_slice(b" = ");
    if (opts.expand_value)(&String::from_utf8_lossy(&full_key(section, key))) {
        result.extend_from_slice(&escape(value));
    } else {
        result.extend_from_slice(value);
    }
    result.push(b'\n');
    result
}

/// (key, value, enabled). A line with no `=` has an empty key and is not
/// enabled. A line whose first character that is not white space is `#` is
/// a disabled key if the rest has an `=`.
fn parse_line(s: &[u8]) -> (&[u8], &[u8], bool) {
    let mut s = s;
    let mut enabled = true;
    if let Some(pos) = s.iter().position(|c| !WS.contains(c)) {
        if s[pos] == b'#' {
            enabled = false;
            s = &s[pos + 1..];
        }
    }
    match s.iter().position(|&c| c == b'=') {
        None => (b"", b"", false),
        // The C++ goes on to look for a trailing comment here and then does
        // not use what it found: the value keeps its comment, and `expand`
        // removes it.
        Some(pos) => (trim(&s[..pos]), trim(&s[pos + 1..]), enabled),
    }
}

/// `std::getline` until it fails: the lines of `text` without their
/// newline. A last line without a newline is a line; nothing after a final
/// newline is not.
fn lines_of(text: &[u8]) -> impl Iterator<Item = &[u8]> {
    let mut rest = text;
    std::iter::from_fn(move || {
        if rest.is_empty() {
            return None;
        }
        match rest.iter().position(|&c| c == b'\n') {
            Some(pos) => {
                let line = &rest[..pos];
                rest = &rest[pos + 1..];
                Some(line)
            }
            None => {
                let line = rest;
                rest = &rest[rest.len()..];
                Some(line)
            }
        }
    })
}

#[derive(Default)]
struct KeyInfo {
    enabled: Vec<usize>,
    disabled: Vec<usize>,
}

/// The position past the end of the file, where a new section goes (C++
/// `std::numeric_limits<std::size_t>::max()`)
const END: usize = usize::MAX;

/// Why an edit failed
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConfigFileError(pub String);

impl std::fmt::Display for ConfigFileError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}
impl std::error::Error for ConfigFileError {}

/// Config file editor that attempts to preserve ordering and comments (C++
/// `psibase::ConfigFile`).
///
/// Use: [`parse`](Self::parse) the existing file; [`set`](Self::set) every
/// property that has a value now and [`keep`](Self::keep) the ones that are
/// not being edited; [`write`](Self::write). A key of the old file that was
/// neither set nor kept is commented out (`# key = old`), and a section
/// that ends up with no key is removed.
pub struct ConfigFile {
    /// every line ends with a \n
    lines: Vec<Vec<u8>>,
    keys: BTreeMap<Vec<u8>, KeyInfo>,
    insertions: BTreeMap<usize, Vec<u8>>,
    section_insert_points: BTreeMap<Vec<u8>, usize>,
    opts: ConfigFileOptions,
}

impl ConfigFile {
    pub fn new(opts: ConfigFileOptions) -> Self {
        ConfigFile {
            lines: Vec::new(),
            keys: BTreeMap::new(),
            insertions: BTreeMap::new(),
            section_insert_points: BTreeMap::new(),
            opts,
        }
    }

    /// Loads an existing config file. Comments and property order from the
    /// existing file will be preserved. Property values will only be
    /// preserved if they are explicitly kept.
    pub fn parse(&mut self, file: &[u8]) {
        let mut section: Vec<u8> = Vec::new();
        let mut default_section_set = false;
        for line in lines_of(file) {
            if !default_section_set {
                let trimmed = trim(line);
                if trimmed.is_empty() {
                    self.section_insert_points
                        .entry(Vec::new())
                        .or_insert(self.lines.len() + 1);
                    default_section_set = true;
                } else if trimmed[0] != b'#' {
                    self.section_insert_points
                        .entry(Vec::new())
                        .or_insert(self.lines.len());
                    default_section_set = true;
                }
            }
            if is_section(line) {
                section = parse_section(line).to_vec();
                self.section_insert_points
                    .entry(section.clone())
                    .or_insert(self.lines.len() + 1);
            } else {
                let (key, _value, enabled) = parse_line(line);
                if !key.is_empty() {
                    let info = self.keys.entry(full_key(&section, key)).or_default();
                    if enabled {
                        info.enabled.push(self.lines.len());
                    } else {
                        info.disabled.push(self.lines.len());
                    }
                }
            }
            let mut owned = line.to_vec();
            owned.push(b'\n');
            self.lines.push(owned);
        }
    }

    fn find_section(&mut self, section: &[u8]) -> usize {
        if let Some(&point) = self.section_insert_points.get(section) {
            return point;
        }
        self.section_insert_points.insert(section.to_vec(), END);
        let ins = self.insertions.entry(END).or_default();
        ins.extend_from_slice(b"\n[");
        ins.extend_from_slice(section);
        ins.extend_from_slice(b"]\n");
        END
    }

    fn edit(&mut self, location: usize, key: &[u8], value: &[u8]) -> Result<(), ConfigFileError> {
        let line = std::mem::take(&mut self.lines[location]);
        let (old_key, old_value, enabled) = parse_line(&line);
        // The C++ asks expandValue about the key as it was passed to set,
        // without its section, here; and about the full key when it adds a
        // new line (editLine). psinode's rule looks at the full key
        // (".command"), so an existing `command` line of a pipe logger is
        // compared and rewritten as an expanded value. Kept as it is.
        let expanded = (self.opts.expand_value)(&String::from_utf8_lossy(key));
        let mut new_line;
        if !enabled || eval(&self.opts, key, old_value) != value {
            // Using old_key instead of key handles the case where a key is
            // defined outside its regular section
            new_line = old_key.to_vec();
            new_line.extend_from_slice(b" = ");
            if expanded {
                new_line.extend_from_slice(&escape(value));
            } else {
                if value.contains(&b'\n') {
                    self.lines[location] = line;
                    return Err(ConfigFileError(format!(
                        "Cannot handle newline in {}",
                        String::from_utf8_lossy(key)
                    )));
                }
                new_line.extend_from_slice(value);
            }
            new_line.push(b'\n');
        } else {
            // Preserve the original spelling if the value hasn't changed
            new_line = line;
        }
        let ins = self.insertions.entry(location + 1).or_default();
        new_line.extend_from_slice(ins);
        *ins = new_line;
        // The line is left empty (taken above): this lets post_process know
        // which keys have been updated.
        Ok(())
    }

    /// Sets the value of a property. For top level properties, the section
    /// should be the empty string. If a comment is specified, it will be
    /// used only when adding a new property to the config file. The value
    /// is escaped where it would otherwise fail to round-trip.
    pub fn set(
        &mut self,
        section: &str,
        key: &str,
        value: &str,
        comment: &str,
    ) -> Result<(), ConfigFileError> {
        let (section, key, value) = (section.as_bytes(), key.as_bytes(), value.as_bytes());
        match self.keys.get(&full_key(section, key)) {
            None => {
                // figure out where to insert the new key
                let point = self.find_section(section);
                let new_line = edit_line(&self.opts, section, key, value);
                let line = self.insertions.entry(point).or_default();
                if !comment.is_empty() {
                    line.extend_from_slice(b"# ");
                    line.extend_from_slice(comment.as_bytes());
                    line.push(b'\n');
                }
                line.extend_from_slice(&new_line);
            }
            Some(info) => {
                let location = match info.enabled.first() {
                    Some(&first) => first,
                    None => info.disabled[0],
                };
                self.edit(location, key, value)?;
                self.section_insert_points
                    .insert(section.to_vec(), location + 1);
            }
        }
        Ok(())
    }

    /// Sets a multi-value property. `normalize` is used to determine
    /// whether two property values are equivalent.
    pub fn set_multi(
        &mut self,
        section: &str,
        key: &str,
        values: &[String],
        normalize: impl Fn(&str) -> String,
        comment: &str,
    ) -> Result<(), ConfigFileError> {
        let (section, key) = (section.as_bytes(), key.as_bytes());
        let normalize =
            |v: &[u8]| -> Vec<u8> { normalize(&String::from_utf8_lossy(v)).into_bytes() };
        let Some(info) = self.keys.get(&full_key(section, key)) else {
            // No value and no line: nothing to write. (It wrote the comment
            // alone, once more at every rewrite: x-admin sends `peer: []`.)
            if values.is_empty() {
                return Ok(());
            }
            // figure out where to insert the new key
            let point = self.find_section(section);
            let mut text = Vec::new();
            if !comment.is_empty() {
                text.extend_from_slice(b"# ");
                text.extend_from_slice(comment.as_bytes());
                text.push(b'\n');
            }
            for value in values {
                text.extend_from_slice(&edit_line(&self.opts, section, key, value.as_bytes()));
            }
            self.insertions
                .entry(point)
                .or_default()
                .extend_from_slice(&text);
            return Ok(());
        };
        let enabled = info.enabled.clone();
        let mut locations: BTreeMap<Vec<u8>, usize> = BTreeMap::new();
        for group in [&info.enabled, &info.disabled] {
            for &loc in group {
                // The key of the line as it is written there
                let (line_key, value, _) = parse_line(&self.lines[loc]);
                locations
                    .entry(normalize(&eval(&self.opts, line_key, value)))
                    .or_insert(loc);
            }
        }
        let mut insert_point = self.find_section(section);
        for value in values {
            let value = value.as_bytes();
            match locations.get(&normalize(value)) {
                None => {
                    let line = edit_line(&self.opts, section, key, value);
                    self.insertions
                        .entry(insert_point)
                        .or_default()
                        .extend_from_slice(&line);
                }
                Some(&location) if self.lines[location].is_empty() => {
                    // Multiple values for the same key. Make sure that they
                    // appear in order
                    insert_point = location + 1;
                    let line = edit_line(&self.opts, section, key, value);
                    self.insertions
                        .entry(insert_point)
                        .or_default()
                        .extend_from_slice(&line);
                }
                Some(&location) => {
                    self.edit(location, key, value)?;
                    insert_point = location + 1;
                }
            }
        }
        // Finally, delete any values that were not overwritten
        for location in enabled {
            self.lines[location].clear();
        }
        Ok(())
    }

    /// Preserves the existing values of the key. This is for properties
    /// that are not modified through the HTTP API.
    pub fn keep(&mut self, section: &str, key: &str) {
        let (section, key) = (section.as_bytes(), key.as_bytes());
        if let Some(info) = self.keys.get(&full_key(section, key)) {
            for &location in &info.enabled {
                let mut line = std::mem::take(&mut self.lines[location]);
                let ins = self.insertions.entry(location + 1).or_default();
                line.extend_from_slice(ins);
                *ins = line;
                self.section_insert_points
                    .insert(section.to_vec(), location + 1);
            }
        }
    }

    /// Whether the file has an enabled line for the key (C++
    /// `ConfigFile::has`).
    pub fn has(&self, section: &str, key: &str) -> bool {
        self.keys
            .get(&full_key(section.as_bytes(), key.as_bytes()))
            .is_some_and(|info| !info.enabled.is_empty())
    }

    /// Preserves the existing values of every key of the file for which
    /// `pred` (given `section.key`, or `key` at the top level) is true (C++
    /// `ConfigFile::keepIf`). Call it after every `set` and `keep`: what
    /// [`write`](Self::write) comments out is then only what the caller
    /// owns and did not set.
    pub fn keep_if(&mut self, pred: impl Fn(&[u8]) -> bool) {
        for (key, info) in &self.keys {
            if !pred(key) {
                continue;
            }
            for &location in &info.enabled {
                // (a line that was set or kept already is empty)
                let mut line = std::mem::take(&mut self.lines[location]);
                let ins = self.insertions.entry(location + 1).or_default();
                line.extend_from_slice(ins);
                *ins = line;
            }
        }
    }

    fn post_process(&mut self) {
        // disable formerly enabled keys
        for info in self.keys.values() {
            for &line in &info.enabled {
                if !self.lines[line].is_empty() {
                    let mut disabled = b"# ".to_vec();
                    disabled.extend_from_slice(&self.lines[line]);
                    self.lines[line] = disabled;
                }
            }
        }
        // delete empty sections
        let end = self.lines.len();
        let find_section_from = |lines: &[Vec<u8>], from: usize| {
            (from..end).find(|&i| is_section(&lines[i])).unwrap_or(end)
        };
        let mut iter = find_section_from(&self.lines, 0);
        while iter != end {
            let next_section = find_section_from(&self.lines, iter + 1);
            let next_insert_point = self.insertions.range(iter + 1..).next().map(|(k, _)| *k);
            if next_insert_point.map_or(true, |point| point > next_section) {
                // If the section is preceded by a blank line, remove it
                if let Some(insert_here) = self.insertions.get_mut(&iter) {
                    if insert_here.ends_with(b"\n\n") {
                        insert_here.pop();
                    }
                } else if iter != 0 && self.lines[iter - 1] == b"\n" {
                    self.lines[iter - 1].clear();
                }
                // If the section ends with a blank line, do not remove it
                let mut section_end = next_section - 1;
                if self.lines[section_end] != b"\n" {
                    section_end += 1;
                }
                while iter < section_end {
                    self.lines[iter].clear();
                    iter += 1;
                }
            }
            iter = next_section;
        }
    }

    /// The edited file. With `preserve`, keys that were neither set nor
    /// kept stay as they are instead of being commented out (the node uses
    /// this when it only adds a key, `programs/psinode/main.cpp:2239`).
    pub fn write(&mut self, preserve: bool) -> Vec<u8> {
        if !preserve {
            self.post_process();
        }
        let mut out = Vec::new();
        for (i, line) in self.lines.iter().enumerate() {
            if let Some(ins) = self.insertions.get(&i) {
                out.extend_from_slice(ins);
            }
            out.extend_from_slice(line);
        }
        // handle all insertions past the end of the original file
        for (_, ins) in self.insertions.range(self.lines.len()..) {
            out.extend_from_slice(ins);
        }
        out
    }
}

/// One `key = value` of a config file (the `boost::program_options::option`
/// that the C++ `parse_config_file` makes)
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConfigOption {
    /// `section.key`
    pub key: String,
    /// The value, expanded unless the options say otherwise for this key
    pub value: String,
    /// The value as it is written in the file
    pub original_value: String,
    /// Not one of the registered options
    pub unregistered: bool,
    /// The key and the value are UTF-8. If not, the texts here have U+FFFD
    /// in place of what was not; a JSON document cannot hold the value
    /// (the C++ node fails when it publishes its configuration).
    pub valid_utf8: bool,
}

/// Reads a config file as options (C++ `psibase::parse_config_file`).
///
/// `registered` are the names the program knows; a name that ends in `*`
/// registers every key with that prefix (`logger.*`). Another key is
/// unregistered: an error unless the options allow it,
/// `<filename>:<line>: Unknown option <key>`.
///
/// Differences from `boost::program_options::parse_config_file`, as in the
/// C++: double-quoted strings in values, `#` inside one does not begin a
/// comment, backslash escapes, `$VAR`.
pub fn parse_config_file(
    file: &[u8],
    registered: &[&str],
    cfg: &ConfigFileOptions,
    filename: &str,
) -> Result<Vec<ConfigOption>, ConfigFileError> {
    let mut exact_options: Vec<&str> = Vec::new();
    let mut prefix_options: Vec<&str> = Vec::new();
    for name in registered {
        if name.is_empty() {
            continue;
        }
        match name.strip_suffix('*') {
            Some(prefix) => prefix_options.push(prefix),
            None => exact_options.push(name),
        }
    }
    exact_options.sort();
    prefix_options.sort();
    let allowed_option = |key: &str| {
        if exact_options.binary_search(&key).is_ok() {
            return true;
        }
        // The last prefix that does not sort after the key
        let next = prefix_options.partition_point(|p| *p <= key);
        next != 0 && key.starts_with(prefix_options[next - 1])
    };
    let mut result = Vec::new();
    let mut section: Vec<u8> = Vec::new();
    for (index, line) in lines_of(file).enumerate() {
        if is_section(line) {
            section = parse_section(line).to_vec();
            continue;
        }
        let (key, value, enabled) = parse_line(line);
        if !enabled {
            continue;
        }
        let k = full_key(&section, key);
        let key_text = String::from_utf8_lossy(&k).into_owned();
        let unregistered = !allowed_option(&key_text);
        if unregistered && !cfg.allow_unregistered {
            return Err(ConfigFileError(format!(
                "{}:{}: Unknown option {}",
                filename,
                index + 1,
                key_text
            )));
        }
        let expanded = eval(cfg, &k, value);
        result.push(ConfigOption {
            valid_utf8: std::str::from_utf8(&k).is_ok() && std::str::from_utf8(&expanded).is_ok(),
            value: String::from_utf8_lossy(&expanded).into_owned(),
            original_value: String::from_utf8_lossy(value).into_owned(),
            key: key_text,
            unregistered,
        });
    }
    Ok(result)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn psinode_options() -> ConfigFileOptions {
        ConfigFileOptions {
            expand_value: |key| !key.ends_with(".command"),
            allow_unregistered: true,
        }
    }

    fn text(bytes: Vec<u8>) -> String {
        String::from_utf8(bytes).unwrap()
    }

    #[test]
    fn reads_values() {
        std::env::set_var("PSINODE_CONFIG_TEST_VAR", "/data");
        let file = b"# comment\n\
            a = 1\n\
            b = \"x # y\"   # trailing\n\
            c = a\\ b\\\"c\\n\n\
            d = $PSINODE_CONFIG_TEST_VAR/packages ${x} $ $PSINODE_CONFIG_TEST_UNSET.\n\
            # e = disabled\n\
            no equals sign\n\
            [logger.stderr]\n\
            type = console\n\
            command = \"keep\" $this # all\n\
            [other.]\n\
            f=g=h\n";
        let opts = parse_config_file(
            file,
            &["a", "b", "c", "d", "logger.*"],
            &psinode_options(),
            "f",
        )
        .unwrap();
        let got: Vec<(&str, &str, bool)> = opts
            .iter()
            .map(|o| (o.key.as_str(), o.value.as_str(), o.unregistered))
            .collect();
        assert_eq!(
            got,
            [
                ("a", "1", false),
                ("b", "x # y", false),
                ("c", "a b\"c\n", false),
                ("d", "/data/packages ${x} $ .", false),
                ("logger.stderr.type", "console", false),
                ("logger.stderr.command", "\"keep\" $this # all", false),
                ("other.f", "g=h", true),
            ]
        );
        assert_eq!(opts[1].original_value, "\"x # y\"   # trailing");
        let strict = ConfigFileOptions::default();
        assert_eq!(
            parse_config_file(
                file,
                &["a", "b", "c", "d", "logger.*"],
                &strict,
                "dir/config"
            )
            .unwrap_err()
            .to_string(),
            "dir/config:12: Unknown option other.f"
        );
    }

    #[test]
    fn set_keeps_comments_and_order() {
        let original = b"# psinode configuration\n\
            \n\
            p2p      = off\n\
            # producer = psibase\n\
            listen   = 8080\n\
            mount    = /packages\n\
            service-threads = 4\n\
            \n\
            [logger.stderr]\n\
            type   = console\n\
            filter = Severity >= info\n";
        let mut file = ConfigFile::new(psinode_options());
        file.parse(original);
        file.set(
            "",
            "producer",
            "prod",
            "The name to use for block production",
        )
        .unwrap();
        file.set_multi(
            "",
            "listen",
            &["8080".into(), "/tmp/socket".into()],
            |s| s.to_string(),
            "c",
        )
        .unwrap();
        file.set("", "service-threads", "8", "").unwrap();
        file.set("", "http-timeout", "4 s", "The timeout").unwrap();
        file.keep("", "mount");
        file.set("logger.stderr", "type", "console", "").unwrap();
        file.set("logger.stderr", "filter", "Severity >= debug", "")
            .unwrap();
        file.set("logger.stderr", "format", "{Message} #1", "")
            .unwrap();
        file.set("logger.file", "type", "file", "").unwrap();
        assert_eq!(
            text(file.write(false)),
            "# psinode configuration\n\
             \n\
             # p2p      = off\n\
             producer = prod\n\
             listen   = 8080\n\
             listen = /tmp/socket\n\
             mount    = /packages\n\
             service-threads = 8\n\
             # The timeout\n\
             http-timeout = 4 s\n\
             \n\
             [logger.stderr]\n\
             type   = console\n\
             filter = Severity >= debug\n\
             format = {Message} \\#1\n\
             \n\
             [logger.file]\n\
             type = file\n"
        );
    }

    #[test]
    fn a_section_with_no_key_left_is_removed() {
        let original = b"a = 1\n\
            \n\
            [logger.one]\n\
            # about one\n\
            type = console\n\
            \n\
            [logger.two]\n\
            type = file\n";
        let mut file = ConfigFile::new(psinode_options());
        file.parse(original);
        file.set("", "a", "1", "").unwrap();
        file.set("logger.two", "type", "file", "").unwrap();
        assert_eq!(
            text(file.write(false)),
            "a = 1\n\n[logger.two]\ntype = file\n"
        );

        let mut file = ConfigFile::new(psinode_options());
        file.parse(original);
        file.set("", "a", "1", "").unwrap();
        file.set("logger.one", "type", "console", "").unwrap();
        assert_eq!(
            text(file.write(false)),
            "a = 1\n\n[logger.one]\n# about one\ntype = console\n"
        );
    }

    #[test]
    fn preserve_leaves_everything_else() {
        let original = b"a = 1\nkey = old\nb = 2\n";
        let mut file = ConfigFile::new(psinode_options());
        file.parse(original);
        file.set_multi(
            "",
            "key",
            &["old".into(), "{\"x\":\"y\"}".into()],
            |s| s.to_string(),
            "",
        )
        .unwrap();
        assert_eq!(
            text(file.write(true)),
            "a = 1\nkey = old\nkey = {\\\"x\\\":\\\"y\\\"}\nb = 2\n"
        );
    }

    #[test]
    fn the_odd_corners_of_the_cpp() {
        // An empty file has no place for top level keys: a section with no
        // name is made for them.
        let mut file = ConfigFile::new(psinode_options());
        file.parse(b"");
        file.set("", "a", "1", "").unwrap();
        assert_eq!(text(file.write(false)), "\n[]\na = 1\n");
        // ...which reads back as the top level.
        let opts = parse_config_file(b"\n[]\na = 1\n", &["a"], &psinode_options(), "f").unwrap();
        assert_eq!(opts[0].key, "a");

        // A last line without a newline gets one.
        let mut file = ConfigFile::new(psinode_options());
        file.parse(b"a = 1\nb = 2");
        file.keep("", "a");
        file.keep("", "b");
        assert_eq!(text(file.write(false)), "a = 1\nb = 2\n");

        // A new `command` is written as it is; an existing one that changes
        // is escaped, although it is read without unescaping.
        let mut file = ConfigFile::new(psinode_options());
        file.parse(b"x = 1\n[logger.p]\ncommand = old\n");
        file.keep("", "x");
        file.set("logger.p", "command", "cat > \"$F\" # x", "")
            .unwrap();
        file.set("logger.q", "command", "cat > \"$F\" # x", "")
            .unwrap();
        assert_eq!(
            text(file.write(false)),
            "x = 1\n[logger.p]\ncommand = cat > \\\"\\$F\\\" \\# x\n\n[logger.q]\ncommand = cat > \"$F\" # x\n"
        );
    }

    // ---- gofractally/psibase#2389: what a rewrite keeps. The same cases,
    // with the same text, as libraries/psibase/native/tests/
    // ConfigFileTests.cpp.

    const REWRITE_ORIGINAL: &[u8] = b"# my node\n\
        producer = prod\n\
        listen   = 8080\n\
        # usage: an hour is too long here\n\
        usage-window = 1800\n\
        ui-events = off\n\
        no-such-option = kept # with its comment\n\
        mount = /a\n\
        mount = /b\n\
        service-threads = 4\n\
        \n\
        [logger.stderr]\n\
        type   = console\n\
        filter = Severity >= info\n\
        \n\
        [other]\n\
        x = 1\n";

    fn is_document_key(key: &[u8]) -> bool {
        matches!(
            key,
            b"producer" | b"listen" | b"service-threads" | b"http-timeout"
        ) || key.starts_with(b"logger.")
    }

    fn rewrite(keep_others: bool, producer: bool) -> String {
        let mut file = ConfigFile::new(psinode_options());
        file.parse(REWRITE_ORIGINAL);
        if producer {
            file.set("", "producer", "prod", "").unwrap();
        }
        file.set_multi("", "listen", &["8080".into()], |s| s.to_string(), "")
            .unwrap();
        file.set("", "service-threads", "6", "").unwrap();
        file.set("logger.stderr", "type", "console", "").unwrap();
        file.set("logger.stderr", "filter", "Severity >= debug", "")
            .unwrap();
        file.keep("", "mount");
        if keep_others {
            file.keep_if(|key| !is_document_key(key));
        }
        text(file.write(false))
    }

    /// The fault: without `keep_if` every line that was neither set nor
    /// kept by name is commented out, and a section nobody set is removed.
    #[test]
    fn a_rewrite_without_keep_if_comments_out_what_it_was_not_told_about() {
        assert_eq!(
            rewrite(false, true),
            "# my node\n\
             producer = prod\n\
             listen   = 8080\n\
             # usage: an hour is too long here\n\
             # usage-window = 1800\n\
             # ui-events = off\n\
             # no-such-option = kept # with its comment\n\
             mount = /a\n\
             mount = /b\n\
             service-threads = 6\n\
             \n\
             [logger.stderr]\n\
             type   = console\n\
             filter = Severity >= debug\n"
        );
    }

    /// The fix: every line the caller does not own stays as it is, in its
    /// place, with its comment; a key nobody knows too.
    #[test]
    fn keep_if_keeps_every_line_the_document_does_not_own() {
        assert_eq!(
            rewrite(true, true),
            "# my node\n\
             producer = prod\n\
             listen   = 8080\n\
             # usage: an hour is too long here\n\
             usage-window = 1800\n\
             ui-events = off\n\
             no-such-option = kept # with its comment\n\
             mount = /a\n\
             mount = /b\n\
             service-threads = 6\n\
             \n\
             [logger.stderr]\n\
             type   = console\n\
             filter = Severity >= debug\n\
             \n\
             [other]\n\
             x = 1\n"
        );
        // What the document owns and no longer has is still commented out.
        let dropped = rewrite(true, false);
        assert!(dropped.contains("\n# producer = prod\n"), "{dropped}");
        assert!(dropped.contains("\nusage-window = 1800\n"), "{dropped}");
    }

    /// Twice is once: a line that was set or kept already is not written
    /// twice. And a repeated key keeps every value, in order.
    #[test]
    fn keep_if_after_keep_does_not_repeat_a_line() {
        let mut file = ConfigFile::new(psinode_options());
        file.parse(b"a = 1\nb = 2\nc = 3\nd = x\nd = y\n");
        file.set("", "a", "5", "").unwrap();
        file.keep("", "b");
        file.keep_if(|_| true);
        file.keep_if(|_| true);
        assert_eq!(
            text(file.write(false)),
            "a = 5\nb = 2\nc = 3\nd = x\nd = y\n"
        );
    }

    /// `has` is about enabled lines; a list with no value and no line
    /// writes nothing (it wrote its comment alone, at every rewrite).
    #[test]
    fn has_and_an_empty_new_list() {
        let mut file = ConfigFile::new(psinode_options());
        file.parse(b"a = 1\n# b = 2\n[service]\nc = 3\n");
        assert!(
            file.has("", "a")
                && !file.has("", "b")
                && file.has("service", "c")
                && !file.has("", "c")
        );
        file.set_multi("", "peer", &[], |s| s.to_string(), "Service defined option")
            .unwrap();
        file.set_multi("logger.x", "y", &[], |s| s.to_string(), "c")
            .unwrap();
        file.keep_if(|_| true);
        assert_eq!(
            text(file.write(false)),
            "a = 1\n# b = 2\n[service]\nc = 3\n"
        );
    }
}
