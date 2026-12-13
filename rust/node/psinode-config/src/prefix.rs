//! The install prefix, from the path of the executable
//! (`libraries/psibase/native/src/prefix.cpp`): the directory that holds
//! the executable, or its parent if that directory is named `bin`. The node
//! finds `share/psibase` (the config template, the packages) under it, and
//! exports it to the config file as `$PREFIX` and `$PSIBASE_DATADIR`.

use std::path::PathBuf;

/// C++ `psibase::installPrefix`
pub fn install_prefix() -> std::io::Result<PathBuf> {
    // The C++ asks the system for the path of the running image
    // (proc_pidpath, /proc/self/exe); so does this.
    let exe = std::env::current_exe()?;
    Ok(prefix_of(exe))
}

fn prefix_of(exe: PathBuf) -> PathBuf {
    let mut prefix = exe.parent().map(PathBuf::from).unwrap_or_default();
    if prefix.file_name().is_some_and(|name| name == "bin") {
        prefix.pop();
    }
    prefix
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn prefix() {
        assert_eq!(
            prefix_of("/opt/psibase/bin/psinode".into()),
            PathBuf::from("/opt/psibase")
        );
        assert_eq!(prefix_of("/build/psinode".into()), PathBuf::from("/build"));
        assert_eq!(prefix_of("/bin/psinode".into()), PathBuf::from("/"));
    }
}
