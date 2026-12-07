//! `--mount hostpath[:mountpath]` (`main.cpp:1801-1808`): the host files
//! the node-local services may read with the native function `readFile`.
//! What a mount is, how a path is resolved under the mounts and what is
//! refused: `MOUNTS.md` beside this crate, `psinode_native::mount`.

use psinode_native::mount::{self, Mounts};
use psinode_options::options::Options;
use psinode_options::startup::Startup;
use crate::settings::Settings;
use std::os::unix::ffi::OsStrExt;

/// The mounts of the options: each is logged as the C++ node logs it.
/// `Err`: a mount the C++ node does not start with either: a host path
/// that does not exist, a mount path that is not rooted or has `.` or `..`
/// in it. A relative host path is relative to the directory the node was
/// started in (not to the config file's), as in the C++.
pub fn of_options(options: &Options, startup: &Startup) -> Result<Mounts, String> {
    let mut mounts = Mounts::new();
    for arg in &options.mount {
        log::info!(target: "psinode", "Mounting {} at {}", arg.host_path, arg.mount_path);
        let host = startup.current_dir_join(&arg.host_path);
        mounts
            .mount(host.as_os_str().as_bytes(), arg.mount_path.as_bytes())
            .map_err(|e| format!("mount {}: {e}", arg.host_path))?;
    }
    Ok(mounts)
}

/// Makes the mounts of the options the mounts of this process. Called once
/// by a program that runs the node, before [`crate::run::run`]: `readFile`
/// reads nothing until it has been.
///
/// A node without node-local services (`Settings::packages`) makes none:
/// only such a service may call `readFile`. `mount` is then among
/// `Settings::not_implemented`, and the stock config file, which mounts the
/// packages directory such an installation does not have, does not stop the
/// node.
pub fn install(options: &Options, startup: &Startup, settings: &Settings) -> Result<(), String> {
    if settings.packages.is_some() {
        mount::install(of_options(options, startup)?);
    }
    Ok(())
}
