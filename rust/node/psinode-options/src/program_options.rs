//! The part of `boost::program_options` that `psinode` uses, ported from
//! Boost's sources (`libs/program_options/src/{cmdline,options_description,
//! value_semantic,variables_map}.cpp`), because how a command line is read
//! is the interface: which abbreviations are accepted, when a value may
//! follow an option, what happens to options the program does not know,
//! the order values are stored and checked in, the texts of the errors and
//! the layout of `--help`.
//!
//! What is here:
//!
//! * the default command line style: `--name value`, `--name=value`,
//!   `-n value`, `-nvalue`, grouped short switches, unambiguous prefixes of
//!   long names (`--prod` for `--producer`), `--` ends the options;
//! * `allow_unregistered`: an option that is not known is kept, with its
//!   original tokens, for the services;
//! * `store`: options from the command line and then from the config file
//!   into one map of variables, first source wins except for composing
//!   options, defaults at the end of each store;
//! * `notify`: every variable in order of its name, which is where the
//!   program's own checks run;
//! * the help text.
//!
//! What is not: positional option descriptions, response files, the other
//! styles, wide characters. `psinode` uses none of them.

use std::collections::{BTreeMap, BTreeSet};

/// A value that was refused. The texts are the Boost ones.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Invalid {
    /// `validation_error::invalid_option_value`, with the text the message
    /// shows as the argument (not always the whole value)
    Value(String),
    /// `validation_error::invalid_bool_value`, with the value in lower case
    Bool(String),
    /// An exception that is not a Boost one (`std::runtime_error` from a
    /// validator): the whole message
    Other(String),
}

/// How an option takes and checks its value (C++ `value_semantic`)
#[derive(Clone)]
pub struct Semantic {
    /// The name of the value in the help text (`value_name`), or `arg`
    pub value_name: &'static str,
    /// The default as the help shows it; empty: not shown
    pub default_text: &'static str,
    /// The default value, as the text it would be given as
    pub default_value: Option<&'static str>,
    /// A `std::vector<T>`: every occurrence adds a value
    pub multiple: bool,
    /// Values from a later source (the config file) are added to those of
    /// an earlier one (the command line) instead of being ignored
    pub composing: bool,
    /// Takes no value (`bool_switch`, `help`)
    pub zero_tokens: bool,
    /// Checks one value
    pub validate: fn(&str) -> Result<(), Invalid>,
}

impl Semantic {
    fn min_tokens(&self) -> usize {
        usize::from(!self.zero_tokens)
    }
    fn max_tokens(&self) -> usize {
        usize::from(!self.zero_tokens)
    }
    /// C++ `typed_value::name()`
    fn name(&self) -> String {
        if self.default_text.is_empty() {
            self.value_name.to_string()
        } else {
            format!("{} (={})", self.value_name, self.default_text)
        }
    }
}

/// C++ `option_description`
#[derive(Clone)]
pub struct OptionDescription {
    /// The long name; one that ends in `*` matches every name with that
    /// prefix
    pub long_name: &'static str,
    /// The short name with its dash (`-p`), or empty
    pub short_name: &'static str,
    pub description: String,
    pub semantic: Semantic,
    /// Not Boost's: an option that is found only by its whole long name,
    /// never by a prefix, and that does not make a prefix ambiguous. The
    /// options `psinode-rs` has and the C++ `psinode` does not are these,
    /// so that every command line the C++ takes is read the same with them
    /// in the table (`options::rust_only_options`).
    pub exact_only: bool,
}

#[derive(PartialEq)]
enum Match {
    No,
    Full,
    Approximate,
}

impl OptionDescription {
    fn matches(&self, option: &str, approx: bool) -> Match {
        let mut result = Match::No;
        if self.exact_only {
            return if self.long_name == option {
                Match::Full
            } else {
                Match::No
            };
        }
        if !self.long_name.is_empty() {
            if let Some(prefix) = self.long_name.strip_suffix('*') {
                // The name ends with '*'. Any specified name with the given
                // prefix is OK.
                if option.starts_with(prefix) {
                    result = Match::Approximate;
                }
            }
            if self.long_name == option {
                result = Match::Full;
            } else if approx && self.long_name.starts_with(option) {
                result = Match::Approximate;
            }
        }
        if result != Match::Full && self.short_name == option {
            result = Match::Full;
        }
        result
    }

    /// The name a value of this option is stored under. For a `*` name it
    /// is the option as it was given.
    fn key<'a>(&'a self, option: &'a str) -> &'a str {
        if !self.long_name.is_empty() {
            if self.long_name.contains('*') {
                option
            } else {
                self.long_name
            }
        } else {
            self.short_name
        }
    }

    fn format_name(&self) -> String {
        if !self.short_name.is_empty() {
            if self.long_name.is_empty() {
                self.short_name.to_string()
            } else {
                format!("{} [ --{} ]", self.short_name, self.long_name)
            }
        } else {
            format!("--{}", self.long_name)
        }
    }

    fn format_parameter(&self) -> String {
        if self.semantic.max_tokens() != 0 {
            self.semantic.name()
        } else {
            String::new()
        }
    }
}

/// An error of the command line or of a value, as Boost words it
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Error(pub String);

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}
impl std::error::Error for Error {}

/// `strip_prefixes`: without leading dashes and slashes
fn strip_prefixes(text: &str) -> &str {
    text.trim_start_matches(['-', '/'])
}

/// The name of an option in an error message. `long_prefix`: the option
/// came from the command line, where the canonical prefix is `--`; from the
/// config file there is none (`error_with_option_name::
/// get_canonical_option_name`).
fn canonical(option: &str, original_token: &str, long_prefix: bool) -> String {
    if option.is_empty() {
        return original_token.to_string();
    }
    if long_prefix {
        format!("--{}", strip_prefixes(option))
    } else {
        strip_prefixes(option).to_string()
    }
}

/// C++ `options_description`: a list of options with a caption
#[derive(Clone, Default)]
pub struct OptionsDescription {
    pub caption: &'static str,
    pub options: Vec<OptionDescription>,
}

const LINE_LENGTH: usize = 80;
const MIN_DESCRIPTION_LENGTH: usize = 40;

impl OptionsDescription {
    pub fn new(caption: &'static str) -> Self {
        OptionsDescription {
            caption,
            options: Vec::new(),
        }
    }

    pub fn add(&mut self, option: OptionDescription) -> &mut Self {
        self.options.push(option);
        self
    }

    /// Every option of `other` too (C++ `add(const options_description&)`,
    /// as far as finding options goes)
    pub fn add_all(&mut self, other: &OptionsDescription) -> &mut Self {
        self.options.extend(other.options.iter().cloned());
        self
    }

    /// C++ `find_nothrow`. `Err` is the list of names of an ambiguous
    /// match.
    fn find_nothrow(
        &self,
        name: &str,
        approx: bool,
    ) -> Result<Option<&OptionDescription>, Vec<String>> {
        let mut found = None;
        let mut had_full_match = false;
        let mut approximate_matches = Vec::new();
        let mut full_matches = Vec::new();
        for option in &self.options {
            match option.matches(name, approx) {
                Match::No => continue,
                Match::Full => {
                    full_matches.push(option.key(name).to_string());
                    found = Some(option);
                    had_full_match = true;
                }
                Match::Approximate => {
                    approximate_matches.push(option.key(name).to_string());
                    if !had_full_match {
                        found = Some(option);
                    }
                }
            }
        }
        if full_matches.len() > 1 {
            return Err(full_matches);
        }
        // If we have a full match, and an approximate match, ignore
        // approximate match instead of reporting error.
        if full_matches.is_empty() && approximate_matches.len() > 1 {
            return Err(approximate_matches);
        }
        Ok(found)
    }

    fn option_column_width(&self) -> usize {
        // Find the maximum width of the option column
        let mut width = 23;
        for option in &self.options {
            let text = format!("  {} {}", option.format_name(), option.format_parameter());
            width = width.max(text.len());
        }
        // this is the column were description should start, if first column
        // is longer, we go to a new line
        let start_of_description_column = LINE_LENGTH - MIN_DESCRIPTION_LENGTH;
        width = width.min(start_of_description_column - 1);
        // add an additional space to improve readability
        width + 1
    }

    /// The help text of these options (C++ `operator<<`)
    pub fn print(&self) -> String {
        let mut out = String::new();
        if !self.caption.is_empty() {
            out.push_str(self.caption);
            out.push_str(":\n");
        }
        let width = self.option_column_width();
        // The options formatting style is stolen from Subversion.
        for option in &self.options {
            format_one(&mut out, option, width, LINE_LENGTH);
            out.push('\n');
        }
        out
    }
}

/// Outputs a paragraph, which has no newline, with word wrapping: each
/// line after the first starts with `indent` spaces, and no line is longer
/// than `line_length` (C++ `format_paragraph`).
fn format_paragraph(out: &mut String, par: &str, mut indent: usize, mut line_length: usize) {
    // Through reminder of this function, 'line_length' will be the length
    // available for characters, not including indent.
    line_length -= indent;
    // index of tab (if present) is used as additional indent relative to
    // first_column_width if paragraph is spanned over multiple lines; if
    // tab is not on first line it is ignored
    let mut par = par.to_string();
    let mut par_indent = match par.find('\t') {
        None => 0,
        Some(pos) => {
            par.remove(pos);
            pos
        }
    };
    if par_indent >= line_length {
        par_indent = 0;
    }
    let par = par.as_bytes();
    if par.len() < line_length {
        out.push_str(std::str::from_utf8(par).unwrap_or_default());
        return;
    }
    let par_end = par.len();
    let mut line_begin = 0;
    let mut first_line = true; // of current paragraph!
    while line_begin < par_end {
        if !first_line {
            // If line starts with space, but second character is not
            // space, remove the leading space. We don't remove double
            // spaces because those might be intentional.
            if par[line_begin] == b' ' && line_begin + 1 < par_end && par[line_begin + 1] != b' ' {
                line_begin += 1;
            }
        }
        let remaining = par_end - line_begin;
        let mut line_end = line_begin + remaining.min(line_length);
        // prevent chopped words
        // Is line_end between two non-space characters?
        if par[line_end - 1] != b' ' && line_end < par_end && par[line_end] != b' ' {
            // find last ' ' in the second half of the current paragraph line
            let last_space = par[line_begin..line_end]
                .iter()
                .rposition(|&c| c == b' ')
                .map_or(line_begin, |pos| line_begin + pos + 1);
            if last_space != line_begin {
                // is last_space within the second half of the current line
                if line_end - last_space < line_length / 2 {
                    line_end = last_space;
                }
            }
        }
        // write line to stream
        out.push_str(&String::from_utf8_lossy(&par[line_begin..line_end]));
        if first_line {
            indent += par_indent;
            // there's less to work with now
            line_length -= par_indent;
            first_line = false;
        }
        // more lines to follow?
        if line_end != par_end {
            out.push('\n');
            out.extend(std::iter::repeat(' ').take(indent));
        }
        // next line starts after of this line
        line_begin = line_end;
    }
}

fn format_description(out: &mut String, desc: &str, first_column_width: usize, line_length: usize) {
    // we need to use one char less per line to work correctly if actual
    // console has longer lines
    let line_length = line_length - 1;
    let mut first = true;
    for paragraph in desc.split('\n') {
        // prepare next line if any
        if !first {
            out.push('\n');
            out.extend(std::iter::repeat(' ').take(first_column_width));
        }
        first = false;
        format_paragraph(out, paragraph, first_column_width, line_length);
    }
}

fn format_one(
    out: &mut String,
    option: &OptionDescription,
    first_column_width: usize,
    line_length: usize,
) {
    let text = format!("  {} {}", option.format_name(), option.format_parameter());
    out.push_str(&text);
    if !option.description.is_empty() {
        if text.len() >= first_column_width {
            // first column is too long, lets put description in new line
            out.push('\n');
            out.extend(std::iter::repeat(' ').take(first_column_width));
        } else {
            out.extend(std::iter::repeat(' ').take(first_column_width - text.len()));
        }
        format_description(out, &option.description, first_column_width, line_length);
    }
}

/// One option of a command line or a config file (C++
/// `boost::program_options::option`)
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ParsedOption {
    /// The option's name; empty for a positional argument
    pub string_key: String,
    pub value: Vec<String>,
    /// The tokens it was made from, for passing them on
    pub original_tokens: Vec<String>,
    /// The program does not know the option
    pub unregistered: bool,
    /// After `--`: stays positional
    pub after_terminator: bool,
    /// From a config file, and its key or value is not UTF-8
    pub not_utf8: bool,
}

impl ParsedOption {
    pub fn new(key: impl Into<String>, value: impl Into<String>, unregistered: bool) -> Self {
        ParsedOption {
            string_key: key.into(),
            value: vec![value.into()],
            original_tokens: Vec::new(),
            unregistered,
            after_terminator: false,
            not_utf8: false,
        }
    }
}

type StyleParser = fn(&OptionsDescription, &mut Vec<String>) -> Result<Vec<ParsedOption>, Error>;

fn ambiguous(option: &str, alternatives: Vec<String>) -> Error {
    // remove duplicates using std::set
    let set: BTreeSet<&String> = alternatives.iter().collect();
    let names: Vec<&String> = set.into_iter().collect();
    let mut text = format!(
        "option '{}' is ambiguous and matches ",
        canonical(option, option, true)
    );
    if names.len() > 1 {
        for name in &names[..names.len() - 1] {
            text += &format!("'--{name}', ");
        }
        text += "and ";
    }
    // there is a programming error if multiple options have the same name...
    if alternatives.len() > 1 && names.len() == 1 {
        text += "different versions of ";
    }
    text += &format!("'--{}'", names[names.len() - 1]);
    Error(text)
}

fn parse_long_option(
    _desc: &OptionsDescription,
    args: &mut Vec<String>,
) -> Result<Vec<ParsedOption>, Error> {
    let tok = &args[0];
    if tok.len() >= 3 && tok.starts_with("--") {
        let (name, adjacent) = match tok.find('=') {
            Some(p) => {
                let name = tok.get(2..p).unwrap_or_default().to_string();
                let adjacent = tok[p + 1..].to_string();
                if adjacent.is_empty() {
                    return Err(Error(format!(
                        "the argument for option '{}' should follow immediately after the equal sign",
                        canonical(&name, &name, true)
                    )));
                }
                (name, adjacent)
            }
            None => (tok[2..].to_string(), String::new()),
        };
        let opt = ParsedOption {
            string_key: name,
            value: if adjacent.is_empty() {
                vec![]
            } else {
                vec![adjacent]
            },
            original_tokens: vec![tok.clone()],
            ..Default::default()
        };
        args.remove(0);
        return Ok(vec![opt]);
    }
    Ok(vec![])
}

fn parse_short_option(
    desc: &OptionsDescription,
    args: &mut Vec<String>,
) -> Result<Vec<ParsedOption>, Error> {
    let tok = args[0].clone();
    let bytes = tok.as_bytes();
    if bytes.len() >= 2 && bytes[0] == b'-' && bytes[1] != b'-' {
        let mut result = Vec::new();
        // The token is taken apart by bytes, as std::string is. A name that
        // is cut inside a character matches no option.
        let mut name = String::from_utf8_lossy(&bytes[..2]).into_owned();
        let mut adjacent = bytes[2..].to_vec();
        // Short options can be 'grouped', so that "-d -a" becomes "-da".
        // Loop, processing one option at a time. We exit the loop when
        // either we've processed all the token, or when the remainder of
        // token is considered to be value, not further grouped option.
        loop {
            let d = desc
                .find_nothrow(&name, false)
                .map_err(|alternatives| ambiguous(&name, alternatives))?;
            if d.is_some_and(|d| d.semantic.max_tokens() == 0) && !adjacent.is_empty() {
                // 'adjacent' is in fact further option.
                result.push(ParsedOption {
                    string_key: name,
                    ..Default::default()
                });
                name = format!("-{}", String::from_utf8_lossy(&adjacent[..1]));
                adjacent.remove(0);
            } else {
                result.push(ParsedOption {
                    string_key: name,
                    value: if adjacent.is_empty() {
                        vec![]
                    } else {
                        vec![String::from_utf8_lossy(&adjacent).into_owned()]
                    },
                    original_tokens: vec![tok.clone()],
                    ..Default::default()
                });
                args.remove(0);
                break;
            }
        }
        return Ok(result);
    }
    Ok(vec![])
}

fn parse_terminator(
    _desc: &OptionsDescription,
    args: &mut Vec<String>,
) -> Result<Vec<ParsedOption>, Error> {
    let mut result = Vec::new();
    if args[0] == "--" {
        for arg in &args[1..] {
            result.push(ParsedOption {
                value: vec![arg.clone()],
                original_tokens: vec![arg.clone()],
                after_terminator: true,
                ..Default::default()
            });
        }
        args.clear();
    }
    Ok(result)
}

const STYLE_PARSERS: [StyleParser; 3] = [parse_long_option, parse_short_option, parse_terminator];

/// C++ `cmdline::finish_option`: checks that the option is known (or keeps
/// it as unregistered) and gives it the value that follows it.
fn finish_option(
    desc: &OptionsDescription,
    opt: &mut ParsedOption,
    other_tokens: &mut Vec<String>,
) -> Result<(), Error> {
    if opt.string_key.is_empty() {
        return Ok(());
    }
    // First check that the option is valid, and get its description.
    let Some(d) = desc
        .find_nothrow(&opt.string_key, true)
        .map_err(|alternatives| ambiguous(&opt.string_key, alternatives))?
    else {
        opt.unregistered = true;
        return Ok(());
    };
    // Canonize the name
    opt.string_key = d.key(&opt.string_key).to_string();
    // We check that the min/max number of tokens for the option agrees
    // with the number of tokens we have. The 'adjacent_value' (the value in
    // --foo=1) counts as a separate token, and if present must be consumed.
    // The following tokens on the command line may be left unconsumed.
    let mut min_tokens = d.semantic.min_tokens();
    let max_tokens = d.semantic.max_tokens();
    let present_tokens = opt.value.len() + other_tokens.len();
    let missing = |name: &str| {
        Error(format!(
            "the required argument for option '{}' is missing",
            canonical(name, name, true)
        ))
    };
    if present_tokens < min_tokens {
        return Err(missing(&opt.string_key));
    }
    if !opt.value.is_empty() && max_tokens == 0 {
        return Err(Error(format!(
            "option '{}' does not take any arguments",
            canonical(&opt.string_key, &opt.string_key, true)
        )));
    }
    // Grab min_tokens values from other_tokens, but only if those tokens
    // are not recognized as options themselves.
    min_tokens = min_tokens.saturating_sub(opt.value.len());
    // Everything's OK, move the values to the result.
    while !other_tokens.is_empty() && min_tokens > 0 {
        min_tokens -= 1;
        // check if extra parameter looks like a known option: we use style
        // parsers to check if it is syntactically an option, additionally
        // we check if an option_description exists
        let mut followed_option = Vec::new();
        for parser in STYLE_PARSERS {
            let mut next_token = vec![other_tokens[0].clone()];
            followed_option = parser(desc, &mut next_token)?;
            if !followed_option.is_empty() {
                break;
            }
        }
        if !followed_option.is_empty() {
            // The whole token, dashes and all, is looked up here; it finds
            // an option only when it is a short name ("-p").
            let known = desc
                .find_nothrow(&other_tokens[0], true)
                .map_err(|alternatives| ambiguous(&opt.string_key, alternatives))?;
            if known.is_some() {
                return Err(missing(&opt.string_key));
            }
        }
        let token = other_tokens.remove(0);
        opt.value.push(token.clone());
        opt.original_tokens.push(token);
    }
    Ok(())
}

/// Reads a command line (without the program name) against `desc`,
/// keeping what it does not know (C++ `command_line_parser(args).options(
/// desc).allow_unregistered().run()`).
pub fn parse_command_line(
    desc: &OptionsDescription,
    args: &[String],
) -> Result<Vec<ParsedOption>, Error> {
    // The parsing is done by having a set of 'style parsers' and trying
    // them in order. Each parser is passed a vector of unparsed tokens and
    // can consume some of them (by removing elements on front) and return a
    // vector of options.
    let mut args: Vec<String> = args.to_vec();
    let mut result = Vec::new();
    while !args.is_empty() {
        let mut ok = false;
        for parser in STYLE_PARSERS {
            let current_size = args.len();
            let mut next = parser(desc, &mut args)?;
            // Check that option names are valid, and that all values are in
            // place.
            if !next.is_empty() {
                let last = next.len() - 1;
                for opt in &mut next[..last] {
                    finish_option(desc, opt, &mut Vec::new())?;
                }
                // For the last option, pass the unparsed tokens so that
                // they can be added to next.back()'s values if appropriate.
                finish_option(desc, &mut next[last], &mut args)?;
                result.append(&mut next);
            }
            if args.len() != current_size {
                ok = true;
                break;
            }
        }
        if !ok {
            let token = args.remove(0);
            result.push(ParsedOption {
                value: vec![token.clone()],
                original_tokens: vec![token],
                ..Default::default()
            });
        }
    }
    // (An option that could take more tokens than its minimum would take
    // following positional ones here. No option of psinode can: each takes
    // exactly one value or none.)
    for opt in &result {
        if !opt.string_key.is_empty() {
            desc.find_nothrow(&opt.string_key, true)
                .map_err(|alternatives| ambiguous(&opt.string_key, alternatives))?;
        }
    }
    Ok(result)
}

/// The original tokens of the options the program does not know, and of
/// the positional arguments (C++ `collect_unrecognized(options,
/// include_positional)`)
pub fn collect_unrecognized(options: &[ParsedOption]) -> Vec<String> {
    let mut result = Vec::new();
    for opt in options {
        if opt.unregistered || opt.string_key.is_empty() {
            result.extend(opt.original_tokens.iter().cloned());
        }
    }
    result
}

/// One variable: the values of an option (C++ `variable_value`)
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Variable {
    /// One value, or every value of an option that may be given more than
    /// once, in the order they were given
    pub values: Vec<String>,
    /// Nobody gave a value: this is the option's default
    pub defaulted: bool,
}

/// C++ `variables_map`
#[derive(Debug, Clone, Default)]
pub struct VariablesMap {
    map: BTreeMap<String, Variable>,
    final_: BTreeSet<String>,
}

impl VariablesMap {
    pub fn count(&self, name: &str) -> usize {
        usize::from(self.map.contains_key(name))
    }

    pub fn get(&self, name: &str) -> Option<&Variable> {
        self.map.get(name)
    }

    /// The single value of an option
    pub fn value(&self, name: &str) -> Option<&str> {
        self.map
            .get(name)
            .and_then(|v| v.values.first())
            .map(String::as_str)
    }

    /// Every variable in order of its name: the order `notify` runs the
    /// program's checks in
    pub fn iter(&self) -> impl Iterator<Item = (&str, &Variable)> {
        self.map.iter().map(|(k, v)| (k.as_str(), v))
    }

    /// Stores `options`, read against `desc`, and then the defaults of
    /// every option of `desc` that has no value yet (C++ `store`).
    /// `command_line`: where they came from, for the texts of errors.
    pub fn store(
        &mut self,
        options: &[ParsedOption],
        desc: &OptionsDescription,
        command_line: bool,
    ) -> Result<(), Error> {
        let mut new_final = BTreeSet::new();
        // Values stored by this call, to refuse a second one
        let mut stored_now = BTreeSet::new();
        // First, convert/store all given options
        for option in options {
            let option_name = &option.string_key;
            // Skip positional options without name
            if option_name.is_empty() {
                continue;
            }
            // Ignore unregistered option. They cannot be stored (nothing
            // is known about how to read them).
            if option.unregistered {
                continue;
            }
            // If option has final value, skip this assignment
            if self.final_.contains(option_name) {
                continue;
            }
            let original_token = option.original_tokens.first().map_or("", String::as_str);
            let name_in_error = canonical(option_name, original_token, command_line);
            let d = match desc.find_nothrow(option_name, false) {
                Ok(Some(d)) => d,
                Ok(None) => return Err(Error(format!("unrecognised option '{name_in_error}'"))),
                Err(alternatives) => return Err(ambiguous(option_name, alternatives)),
            };
            let variable = self.map.entry(option_name.clone()).or_insert(Variable {
                values: Vec::new(),
                defaulted: true,
            });
            if variable.defaulted {
                // Explicit assignment here erases defaulted value
                *variable = Variable {
                    values: Vec::new(),
                    defaulted: false,
                };
            }
            // Boost leaves the parentheses out when the value is empty
            // (set_substitute_default("value", "argument ('%value%')",
            // "argument")).
            let argument = |value: &str| {
                if value.is_empty() {
                    "argument".to_string()
                } else {
                    format!("argument ('{value}')")
                }
            };
            let invalid = |kind: Invalid, _token: &str| {
                match kind {
                Invalid::Value(value) => Error(format!(
                    "the {} for option '{name_in_error}' is invalid",
                    argument(&value)
                )),
                Invalid::Bool(value) => Error(format!(
                    "the {} for option '{name_in_error}' is invalid. Valid choices are 'on|off', 'yes|no', '1|0' and 'true|false'",
                    argument(&value)
                )),
                Invalid::Other(text) => Error(text),
            }
            };
            if d.semantic.multiple {
                // validate for std::vector<T>: each token on its own
                for token in &option.value {
                    (d.semantic.validate)(token).map_err(|kind| invalid(kind, token))?;
                    variable.values.push(token.clone());
                }
            } else {
                // validators::check_first_occurrence
                if !stored_now.insert(option_name.clone()) || !variable.values.is_empty() {
                    return Err(Error(format!(
                        "option '{name_in_error}' cannot be specified more than once"
                    )));
                }
                if d.semantic.zero_tokens {
                    // bool_switch, help: the value is that it is there
                    variable.values.push(String::new());
                } else {
                    // validators::get_single_string
                    match option.value.as_slice() {
                        [token] => {
                            (d.semantic.validate)(token).map_err(|kind| invalid(kind, token))?;
                            variable.values.push(token.clone());
                        }
                        [] => {
                            return Err(Error(format!(
                                "option '{name_in_error}' requires at least one argument"
                            )))
                        }
                        _ => {
                            return Err(Error(format!(
                                "option '{name_in_error}' only takes a single argument"
                            )))
                        }
                    }
                }
            }
            // The option is not composing, and the value is explicitly
            // provided. Ignore values of this option for subsequent calls
            // to 'store'. We store this to a temporary set, so that several
            // assignment inside *this* 'store' call are allowed.
            if !d.semantic.composing {
                new_final.insert(option_name.clone());
            }
        }
        self.final_.extend(new_final);

        // Second, apply default values.
        for d in &desc.options {
            // The 'key' is empty if options description contains '*'. In
            // that case, default value makes no sense at all.
            if d.long_name.contains('*') {
                continue;
            }
            let key = d.key("");
            if !self.map.contains_key(key) {
                // bool_switch has the default false; an empty vector
                // (default_value({}, "")) is a default too.
                let default = if d.semantic.multiple && d.semantic.default_value.is_some() {
                    Some(Vec::new())
                } else {
                    d.semantic.default_value.map(|v| vec![v.to_string()])
                };
                if let Some(values) = default {
                    self.map.insert(
                        key.to_string(),
                        Variable {
                            values,
                            defaulted: true,
                        },
                    );
                }
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sem(multiple: bool, zero: bool) -> Semantic {
        Semantic {
            value_name: "arg",
            default_text: "",
            default_value: None,
            multiple,
            composing: false,
            zero_tokens: zero,
            validate: |_| Ok(()),
        }
    }

    fn desc() -> OptionsDescription {
        let mut d = OptionsDescription::new("Options");
        let opt = |long, short, semantic| OptionDescription {
            long_name: long,
            short_name: short,
            description: String::new(),
            semantic,
            exact_only: false,
        };
        d.add(opt("producer", "-p", sem(false, false)));
        d.add(opt("proof-timeout-ms", "", sem(false, false)));
        d.add(opt("listen", "-l", sem(true, false)));
        d.add(opt("help", "-h", sem(false, true)));
        d.add(opt("version", "-V", sem(false, true)));
        d.add(opt("debug-services", "", sem(false, true)));
        d
    }

    fn parse(args: &[&str]) -> Result<Vec<(String, Vec<String>, bool)>, String> {
        let args: Vec<String> = args.iter().map(|s| s.to_string()).collect();
        parse_command_line(&desc(), &args)
            .map(|opts| {
                opts.into_iter()
                    .map(|o| (o.string_key, o.value, o.unregistered))
                    .collect()
            })
            .map_err(|e| e.0)
    }

    fn o(key: &str, values: &[&str], unregistered: bool) -> (String, Vec<String>, bool) {
        (
            key.to_string(),
            values.iter().map(|s| s.to_string()).collect(),
            unregistered,
        )
    }

    #[test]
    fn styles() {
        assert_eq!(
            parse(&["--producer", "a"]).unwrap(),
            [o("producer", &["a"], false)]
        );
        assert_eq!(
            parse(&["--producer=a"]).unwrap(),
            [o("producer", &["a"], false)]
        );
        assert_eq!(parse(&["-p", "a"]).unwrap(), [o("producer", &["a"], false)]);
        assert_eq!(parse(&["-pa"]).unwrap(), [o("producer", &["a"], false)]);
        // a prefix that only one option has
        assert_eq!(
            parse(&["--prod", "a"]).unwrap(),
            [o("producer", &["a"], false)]
        );
        assert_eq!(parse(&["--li=1"]).unwrap(), [o("listen", &["1"], false)]);
        // grouped switches
        assert_eq!(
            parse(&["-hV"]).unwrap(),
            [o("help", &[], false), o("version", &[], false)]
        );
        assert_eq!(
            parse(&["-hpa"]).unwrap(),
            [o("help", &[], false), o("producer", &["a"], false)]
        );
        // a value that starts with a dash is a value, unless it is an option
        assert_eq!(
            parse(&["-p", "-x"]).unwrap(),
            [o("producer", &["-x"], false)]
        );
        assert_eq!(
            parse(&["-p", "--listen"]).unwrap(),
            [o("producer", &["--listen"], false)]
        );
    }

    #[test]
    fn unregistered_and_positional() {
        assert_eq!(
            parse(&["--host", "psibase.localhost", "--p2p", "-x", "y"]).unwrap(),
            [
                o("host", &[], true),
                o("", &["psibase.localhost"], false),
                o("p2p", &[], true),
                o("-x", &[], true),
                o("", &["y"], false),
            ]
        );
        assert_eq!(parse(&["--host=a"]).unwrap(), [o("host", &["a"], true)]);
        assert_eq!(
            parse(&["--", "--producer", "a"]).unwrap(),
            [o("", &["--producer"], false), o("", &["a"], false)]
        );
        let args: Vec<String> = ["--host", "h", "-p", "a", "--p2p", "pos"]
            .iter()
            .map(|s| s.to_string())
            .collect();
        let parsed = parse_command_line(&desc(), &args).unwrap();
        assert_eq!(
            collect_unrecognized(&parsed),
            ["--host", "h", "--p2p", "pos"]
        );
    }

    #[test]
    fn errors() {
        assert_eq!(
            parse(&["--producer"]).unwrap_err(),
            "the required argument for option '--producer' is missing"
        );
        assert_eq!(
            parse(&["-p"]).unwrap_err(),
            "the required argument for option '--producer' is missing"
        );
        assert_eq!(
            parse(&["-p", "-l"]).unwrap_err(),
            "the required argument for option '--producer' is missing"
        );
        assert_eq!(
            parse(&["--producer="]).unwrap_err(),
            "the argument for option '--producer' should follow immediately after the equal sign"
        );
        assert_eq!(
            parse(&["--help=1"]).unwrap_err(),
            "option '--help' does not take any arguments"
        );
        assert_eq!(
            parse(&["--pro", "a"]).unwrap_err(),
            "option '--pro' is ambiguous and matches '--producer', and '--proof-timeout-ms'"
        );
    }

    #[test]
    fn store_rules() {
        let d = desc();
        let args = |a: &[&str]| -> Vec<String> { a.iter().map(|s| s.to_string()).collect() };
        let mut vm = VariablesMap::default();
        let cmd = parse_command_line(&d, &args(&["-p", "a", "-l", "1", "-l", "2"])).unwrap();
        vm.store(&cmd, &d, true).unwrap();
        // the config file comes second: the command line's values stay
        let cfg = [
            ParsedOption::new("producer", "b", false),
            ParsedOption::new("listen", "3", false),
            ParsedOption::new("proof-timeout-ms", "5", false),
            ParsedOption::new("other", "x", true),
        ];
        vm.store(&cfg, &d, false).unwrap();
        assert_eq!(vm.value("producer"), Some("a"));
        assert_eq!(vm.get("listen").unwrap().values, ["1", "2"]);
        assert_eq!(vm.value("proof-timeout-ms"), Some("5"));
        assert_eq!(vm.count("other"), 0);

        let mut vm = VariablesMap::default();
        let cmd = parse_command_line(&d, &args(&["-p", "a", "--producer", "b"])).unwrap();
        assert_eq!(
            vm.store(&cmd, &d, true).unwrap_err().0,
            "option '--producer' cannot be specified more than once"
        );
        let mut vm = VariablesMap::default();
        let twice = [
            ParsedOption::new("producer", "a", false),
            ParsedOption::new("producer", "b", false),
        ];
        assert_eq!(
            vm.store(&twice, &d, false).unwrap_err().0,
            "option 'producer' cannot be specified more than once"
        );
    }

    #[test]
    fn paragraphs() {
        let mut out = String::new();
        format_paragraph(&mut out, "Maximum proof-admission CPU time in milliseconds (default 200; independent of objective block CPU)", 40, 79);
        assert_eq!(
            out,
            format!(
                "Maximum proof-admission CPU time in \n{0}milliseconds (default 200; independent \n{0}of objective block CPU)",
                " ".repeat(40)
            )
        );
    }
}
