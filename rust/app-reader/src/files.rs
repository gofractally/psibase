//! The project's files as the reader is given them: by their names, and
//! nothing else of them. A folder is there when a file is below it.

use crate::{fault, Fault};
use alloc::collections::BTreeSet;
use alloc::format;
use alloc::string::{String, ToString};
use alloc::vec::Vec;

/// The names of a project's files, in order.
pub(crate) struct Files<'a> {
    names: BTreeSet<&'a str>,
}

impl<'a> Files<'a> {
    /// The files of these names, given in any order. A file is named by
    /// its path from the project's folder: names with `/` between them,
    /// none of them empty, `.` or `..`, and no `\` and no zero byte.
    pub(crate) fn new(names: impl IntoIterator<Item = &'a str>) -> Result<Files<'a>, Fault> {
        let names: BTreeSet<&str> = names.into_iter().collect();
        for name in &names {
            let a_path = !name.contains(['\\', '\0'])
                && name.split('/').all(|part| !matches!(part, "" | "." | ".."));
            if !a_path {
                return fault(None, format!("the project's files were given with the name `{name}`, which is not a path from the project's folder: names with `/` between them, none of them empty, `.` or `..`"));
            }
        }
        Ok(Files { names })
    }

    /// Whether `path` is a folder: a file is below it. The project's own
    /// folder, `.`, always is.
    pub(crate) fn is_dir(&self, path: &str) -> bool {
        if path == "." {
            return true;
        }
        let below = format!("{path}/");
        self.names
            .range(below.as_str()..)
            .next()
            .is_some_and(|name| name.starts_with(&below))
    }

    pub(crate) fn is_file(&self, path: &str) -> bool {
        self.names.contains(path)
    }

    pub(crate) fn exists(&self, path: &str) -> bool {
        self.is_file(path) || self.is_dir(path)
    }

    /// Every `.cpp` file in `folder` and below it, by its path in the
    /// project, in the order of the paths. Hidden names (a folder's or a
    /// file's, below `folder`) are passed over.
    pub(crate) fn cpp_files(&self, folder: &str) -> Vec<String> {
        let below = match folder {
            "." => String::new(),
            folder => format!("{folder}/"),
        };
        self.names
            .range(below.as_str()..)
            .take_while(|name| name.starts_with(&below))
            .filter(|name| {
                name.ends_with(".cpp")
                    && !name[below.len()..]
                        .split('/')
                        .any(|part| part.starts_with('.'))
            })
            .map(|name| name.to_string())
            .collect()
    }
}
