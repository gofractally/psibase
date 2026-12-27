//! Concurrency is a host resource limit. It never comes from a project, a
//! downloaded bundle, or an inherited Node environment variable.
use anyhow::{Context, Result};
#[cfg(target_os = "linux")]
use std::fs;
use std::io::{BufRead, BufReader};
use std::path::Path;
use std::process::{Command, Output, Stdio};

#[derive(clap::Args, Default)]
pub(super) struct Jobs {
    /// Maximum compiler jobs (1–64). Defaults to CPU and memory based selection.
    #[arg(short = 'j', long, value_name = "N", value_parser = clap::value_parser!(u16).range(1..=64))]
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

#[derive(clap::Args, Default)]
pub(super) struct Resources {
    #[command(flatten)]
    jobs: Jobs,
    /// Limit to 8 GiB of memory, 2 GiB of disk and 600 CPU seconds unless overridden.
    #[arg(long)]
    sandbox: bool,
    /// Process RSS and aggregate compiler linear memory (bytes, KiB, MiB or GiB).
    #[arg(long, visible_alias = "max-mem")]
    max_memory: Option<String>,
    /// Logical scratch and release bytes. Disables persistent JIT caching.
    #[arg(long)]
    max_disk: Option<String>,
    /// Maximum CPU seconds across worker threads.
    #[arg(long)]
    max_cpu: Option<u64>,
    /// Report compiler Wasm fuel (excludes host and web tooling).
    #[arg(long)]
    measure_gas: bool,
    /// Enforce a shared fuel limit across compiler modules.
    #[arg(long)]
    gas_limit: Option<u64>,
    /// Disable Wasmtime disk cache.
    #[arg(long)]
    no_jit_cache: bool,
}
impl Resources {
    pub fn configure(&self, cmd: &mut Command) {
        let jobs = self.jobs.jobs.unwrap_or_else(|| {
            automatic(
                std::thread::available_parallelism()
                    .map(usize::from)
                    .unwrap_or(1),
                available_memory(),
            )
        });
        cmd.arg("-j").arg(jobs.to_string());
        for (k, v) in [
            ("--sandbox", self.sandbox),
            ("--measure-gas", self.measure_gas),
            ("--no-jit-cache", self.no_jit_cache),
        ] {
            if v {
                cmd.arg(k);
            }
        }
        for (k, v) in [
            ("--max-memory", self.max_memory.clone()),
            ("--max-disk", self.max_disk.clone()),
            ("--max-cpu", self.max_cpu.map(|v| v.to_string())),
            ("--gas-limit", self.gas_limit.map(|v| v.to_string())),
        ] {
            if let Some(n) = v {
                cmd.arg(k).arg(n);
            }
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;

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
    fn native_controls_are_forwarded() {
        let mut cmd = Command::new("psidk");
        Resources {
            jobs: Jobs { jobs: Some(4) },
            sandbox: true,
            measure_gas: true,
            max_cpu: Some(12),
            ..Default::default()
        }
        .configure(&mut cmd);
        assert_eq!(
            cmd.get_args().collect::<Vec<_>>(),
            ["-j", "4", "--sandbox", "--measure-gas", "--max-cpu", "12"]
        );
    }
}

// Keep machine-readable reports on stdout. Forward bounded, sanitized
// diagnostics while a compiler runs, including when its result is a failure.
pub(super) fn run(cmd: &mut Command, paths: &[(&Path, &Path)]) -> Result<Output> {
    let mut child = cmd
        .stderr(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .context("launching the native SDK")?;
    let stderr = child.stderr.take().context("opening SDK diagnostics")?;
    let result = std::thread::scope(|s| {
        let logs = s.spawn(move || -> std::io::Result<()> {
            for line in BufReader::new(stderr).split(b'\n') {
                let mut text = String::from_utf8_lossy(&line?)
                    .chars()
                    .filter(|c| !c.is_control() || *c == '\t')
                    .take(8192)
                    .collect::<String>();
                for (staged, actual) in paths {
                    text =
                        text.replace(staged.to_string_lossy().as_ref(), &actual.to_string_lossy());
                }
                eprintln!("{text}");
            }
            Ok(())
        });
        let out = child.wait_with_output()?;
        logs.join()
            .map_err(|_| std::io::Error::other("compiler log reader failed"))??;
        Ok::<_, std::io::Error>(out)
    })?;
    Ok(result)
}
