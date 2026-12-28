//! Concurrency is a host resource limit. It never comes from a project, a
//! downloaded bundle, or an inherited Node environment variable.
use anyhow::{ensure, Result};
use std::{fs, path::Path, process::Command};

#[derive(clap::Args, Default)]
pub(super) struct Jobs {
    /// Maximum compiler jobs (1–256). Defaults to CPU and memory based selection.
    #[arg(short = 'j', long, value_name = "N", value_parser = clap::value_parser!(u16).range(1..=256))]
    jobs: Option<u16>,
}

// Allow room for the SDK, linker and editor, then budget for full rustc
// instances. The scheduler also limits the pool to ready, independent tasks.
fn automatic(cores: usize, memory: Option<u64>) -> u16 {
    const GIB: u64 = 1 << 30;
    let by_memory = memory.unwrap_or_default().saturating_sub(2 * GIB) / (3 * GIB);
    cores.clamp(1, 12).min(by_memory.clamp(1, 12) as usize) as u16
}

#[cfg(target_os = "macos")]
fn available_memory() -> Option<u64> {
    // As in psinode-http, count inactive (reclaimable) and free pages.
    // SAFETY: HOST_VM_INFO64 fills the matching buffer of count integer_t's.
    unsafe {
        let mut vm: libc::vm_statistics64 = std::mem::zeroed();
        let mut count = libc::HOST_VM_INFO64_COUNT;
        #[allow(deprecated)]
        let host = libc::mach_host_self();
        let status = libc::host_statistics64(
            host,
            libc::HOST_VM_INFO64,
            &mut vm as *mut _ as *mut libc::integer_t,
            &mut count,
        );
        if status != libc::KERN_SUCCESS {
            return None;
        }
        let page = u64::try_from(libc::sysconf(libc::_SC_PAGESIZE)).ok()?;
        Some((u64::from(vm.free_count) + u64::from(vm.inactive_count)) * page)
    }
}

#[cfg(target_os = "linux")]
fn available_memory() -> Option<u64> {
    let mem = fs::read_to_string("/proc/meminfo").ok()?;
    let kib = mem
        .lines()
        .find_map(|l| l.strip_prefix("MemAvailable:"))?
        .split_ascii_whitespace()
        .next()?
        .parse::<u64>()
        .ok()?;
    let mut available = kib.checked_mul(1024)?;
    // In containers /proc may report host memory. Account for both the
    // current cgroup v2 limit and any tighter limit imposed by a parent.
    let root = Path::new("/sys/fs/cgroup");
    if let Ok(groups) = fs::read_to_string("/proc/self/cgroup") {
        if let Some(group) = groups.lines().find_map(|l| l.strip_prefix("0::/")) {
            let read = |path| fs::read_to_string(path).ok()?.trim().parse::<u64>().ok();
            let group = Path::new(group);
            if group
                .components()
                .all(|c| matches!(c, std::path::Component::Normal(_)))
            {
                for level in root
                    .join(group)
                    .ancestors()
                    .take_while(|p| p.starts_with(root))
                {
                    if let (Some(max), Some(used)) = (
                        read(level.join("memory.max")),
                        read(level.join("memory.current")),
                    ) {
                        available = available.min(max.saturating_sub(used));
                    }
                }
            }
        }
    }
    Some(available)
}

#[cfg(windows)]
fn available_memory() -> Option<u64> {
    #[repr(C)]
    struct MemoryStatusEx {
        length: u32,
        load: u32,
        total: u64,
        available: u64,
        remaining: [u64; 5],
    }
    #[link(name = "kernel32")]
    extern "system" {
        fn GlobalMemoryStatusEx(status: *mut MemoryStatusEx) -> i32;
    }
    // SAFETY: MEMORYSTATUSEX has two DWORDs followed by seven DWORDLONGs.
    unsafe {
        let mut status: MemoryStatusEx = std::mem::zeroed();
        status.length = std::mem::size_of::<MemoryStatusEx>() as u32;
        (GlobalMemoryStatusEx(&mut status) != 0).then_some(status.available)
    }
}

#[cfg(not(any(target_os = "macos", target_os = "linux", windows)))]
fn available_memory() -> Option<u64> {
    None
}

fn supports_workers(sdk: &Path) -> bool {
    // Older SDKs can launch workers with an empty execArgv, which drops
    // Node's permission flags. Only a trusted driver advertising the
    // permission-preserving protocol may opt in. Never inspect app files.
    let path = sdk.join("build-jobs.mjs");
    if !path.symlink_metadata().is_ok_and(|m| m.is_file()) {
        return false;
    }
    fs::read_to_string(path).is_ok_and(|s| {
        s.lines()
            .any(|l| l == "export const compilerWorkerProtocol = 1;")
    })
}

impl Jobs {
    pub(super) fn configure(&self, cmd: &mut Command, sdk: &Path) -> Result<()> {
        let requested = self.jobs.unwrap_or_else(|| {
            automatic(
                std::thread::available_parallelism()
                    .map(usize::from)
                    .unwrap_or(1),
                available_memory(),
            )
        });
        let count = if requested > 1 && !supports_workers(sdk) {
            ensure!(self.jobs.is_none(),
                "this SDK lacks sandboxed parallel compiler support. Use -j 1 or upgrade the trusted SDK");
            1
        } else {
            requested
        };
        cmd.env("PSIDE_BUILD_THREADS", count.to_string());
        if count > 1 {
            cmd.arg("--allow-worker");
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pside_build::Scratch;

    #[test]
    fn automatic_limits_account_for_cpu_and_memory() {
        let gib = 1_u64 << 30;
        assert_eq!(automatic(18, Some(128 * gib)), 12);
        assert_eq!(automatic(4, Some(128 * gib)), 4);
        assert_eq!(automatic(64, Some(16 * gib)), 4);
        assert_eq!(automatic(8, Some(8 * gib)), 2);
        assert_eq!(automatic(8, Some(gib)), 1);
        assert_eq!(automatic(8, None), 1);
        assert_eq!(automatic(0, Some(64 * gib)), 1);
    }

    #[test]
    fn only_trusted_worker_aware_sdks_can_opt_in() {
        let tmp = Scratch::new(&std::env::temp_dir()).unwrap();
        let sdk = tmp.0.join("sdk");
        fs::create_dir(&sdk).unwrap();
        let driver = sdk.join("build-jobs.mjs");
        let start = |jobs| {
            let mut cmd = Command::new("node");
            cmd.env_clear().arg("--permission");
            Jobs { jobs }.configure(&mut cmd, &sdk)?;
            Ok::<_, anyhow::Error>(cmd)
        };
        let check = |cmd: Command, n: &str| {
            assert_eq!(
                cmd.get_envs().collect::<Vec<_>>(),
                vec![("PSIDE_BUILD_THREADS".as_ref(), Some(n.as_ref()))]
            );
            let mut expected = vec!["--permission"];
            if n != "1" {
                expected.push("--allow-worker");
            }
            assert_eq!(cmd.get_args().collect::<Vec<_>>(), expected);
        };
        check(start(None).unwrap(), "1");
        assert!(start(Some(2)).is_err());
        fs::write(&driver, "export const compilerWorkerProtocol = 2;").unwrap();
        assert!(start(Some(2)).is_err());
        let marker = "export const compilerWorkerProtocol = 1;\n";
        #[cfg(unix)]
        {
            let outside = tmp.0.join("build-jobs.mjs");
            fs::write(&outside, marker).unwrap();
            fs::remove_file(&driver).unwrap();
            std::os::unix::fs::symlink(outside, &driver).unwrap();
            assert!(start(Some(2)).is_err());
            fs::remove_file(&driver).unwrap();
        }
        fs::write(&driver, marker).unwrap();
        check(start(Some(1)).unwrap(), "1");
        check(start(Some(18)).unwrap(), "18");
    }
}
