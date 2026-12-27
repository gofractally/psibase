//! Only this binary's release catalog authorizes native code. Never derive a
//! URL, target, digest, executable path or command line from a remote manifest.
use super::{private, Release};
use anyhow::{bail, ensure, Context, Result};
use flate2::read::GzDecoder;
use reqwest::{redirect::Policy, Url};
use serde::Deserialize;
use sha2::{Digest, Sha256};
use std::{
    fs::{self, File, OpenOptions},
    io::{self, Read, Write},
    os::unix::fs::{MetadataExt, OpenOptionsExt, PermissionsExt},
    path::{Path, PathBuf},
    process::{Command, Stdio},
    time::Duration,
};

#[derive(Deserialize)]
pub(super) struct Target {
    bytes: usize,
    archive: String,
    executable: String,
}

fn allowed(u: &Url) -> bool {
    u.scheme() == "https"
        && u.username().is_empty()
        && u.password().is_none()
        && u.port().is_none()
        && matches!(
            u.host_str(),
            Some(
                "github.com"
                    | "release-assets.githubusercontent.com"
                    | "objects.githubusercontent.com"
            )
        )
}

async fn download(tag: &str, platform: &str, pin: &Target) -> Result<Vec<u8>> {
    let url = format!(
        "https://github.com/gofractally/psisdk/releases/download/v{tag}/psidk-{platform}.tar.gz"
    );
    // A new client is essential. Never pass chain-specific authorities, a
    // socket, local-operator headers or account credentials to the CDN.
    let mut reply = reqwest::Client::builder()
        .https_only(true)
        .user_agent(concat!("clpsi/", env!("CARGO_PKG_VERSION")))
        .gzip(false)
        .connect_timeout(Duration::from_secs(30))
        .timeout(Duration::from_secs(600))
        .redirect(Policy::custom(|r| {
            if r.previous().len() < 5 && allowed(r.url()) {
                r.follow()
            } else {
                r.error("invalid PsiSDK redirect")
            }
        }))
        .build()?
        .get(url)
        .send()
        .await?
        .error_for_status()?;
    ensure!(reply.status() == 200, "unexpected SDK response");
    let mut bytes = Vec::with_capacity(pin.bytes);
    while let Some(chunk) = reply.chunk().await? {
        ensure!(
            chunk.len() <= pin.bytes - bytes.len(),
            "oversized PsiSDK archive"
        );
        bytes.extend_from_slice(&chunk);
    }
    Ok(bytes)
}

fn verify(exe: &Path, target: &Target) -> Result<()> {
    let mut f = OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK)
        .open(exe)?;
    let m = f.metadata()?;
    ensure!(
        m.is_file() && m.len() <= 160 << 20 && m.mode() & 0o022 == 0,
        "invalid SDK executable"
    );
    let mut digest = Sha256::new();
    io::copy(&mut (&mut f).take(m.len() + 1), &mut digest)?;
    ensure!(
        format!("{:x}", digest.finalize()) == target.executable,
        "PsiSDK executable digest mismatch"
    );
    Ok(())
}

fn extract(bytes: &[u8], pin: &Target, stage: &Path) -> Result<()> {
    ensure!(
        bytes.len() == pin.bytes && format!("{:x}", Sha256::digest(bytes)) == pin.archive,
        "PsiSDK archive digest mismatch"
    );
    // No general-purpose unpack. Refuse paths, links, duplicates and devices.
    let mut archive = tar::Archive::new(GzDecoder::new(bytes));
    for entry in archive.entries()? {
        let mut e = entry?;
        let dest = match e.path_bytes().as_ref() {
            b"psidk" => "psidk",
            b"NOTICE.md" => "NOTICE.md",
            b"LICENSE" => "LICENSE",
            b"THIRD-PARTY.txt" => "THIRD-PARTY.txt",
            b"README.md" => "README.md",
            _ => bail!("unexpected file in PsiSDK archive"),
        };
        ensure!(
            e.header().entry_type().is_file() && e.size() <= 160 << 20,
            "invalid SDK member"
        );
        let mut file = OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(0o600)
            .open(stage.join(dest))?;
        ensure!(
            io::copy(&mut e, &mut file)? == e.size(),
            "truncated SDK member"
        );
        file.flush()?;
    }
    let exe = stage.join("psidk");
    verify(&exe, pin)?;
    fs::set_permissions(&exe, fs::Permissions::from_mode(0o700))?;
    Ok(())
}

fn command(exe: &Path) -> Command {
    let mut cmd = Command::new(exe);
    cmd.env_clear().stdin(Stdio::null());
    cmd
}

pub(crate) struct Kit {
    pub dir: PathBuf,
    pub cache: PathBuf,
    // Keep a shared lease until the subprocess exits. Repair waits for readers.
    _lease: Option<File>,
}
impl Kit {
    pub fn cmd(&self, op: &str) -> Command {
        let mut cmd = command(&self.dir.join("psidk"));
        cmd.env("TMPDIR", &self.cache)
            .env("WASM_TOOLKIT_CACHE_DIR", &self.cache)
            .arg(op);
        cmd
    }
    pub fn doctor(&self) -> Result<()> {
        ensure!(
            self.cmd("doctor").stdout(Stdio::null()).status()?.success(),
            "SDK verification failed. Use 'clpsi pside sdk repair' for a managed installation"
        );
        Ok(())
    }
}

impl Release {
    pub(super) fn key(&self, platform: &str, pin: &Target) -> String {
        format!("{}-{platform}-{}", self.version, &pin.executable[..16])
    }
    pub(super) async fn kit(
        &self,
        root: &Path,
        local: Option<&Path>,
        offline: bool,
        repair: bool,
    ) -> Result<Kit> {
        let platform = match (std::env::consts::OS, std::env::consts::ARCH) {
            ("macos", "aarch64") => "macos-arm64",
            ("linux", "x86_64") => "linux-x86_64",
            _ => bail!("no reviewed native PsiSDK for this platform"),
        };
        let pin = self
            .targets
            .get(platform)
            .context("no matching native PsiSDK release")?;
        let cache = root.join("cache");
        private(&cache)?;
        if let Some(path) = local {
            ensure!(path.is_absolute(), "choose an absolute native SDK path");
            let p = path.canonicalize()?;
            let dir = if p.file_name() == Some("ide".as_ref()) && !p.join("ide").exists() {
                p.parent().context("missing SDK root")?.to_owned()
            } else {
                p
            };
            verify(&dir.join("psidk"), pin)
                .context("expected an installed, matching native PsiSDK (--sdk DIR)")?;
            return Ok(Kit {
                dir,
                cache,
                _lease: None,
            });
        }
        let key = self.key(platform, pin);
        let dir = root.join(&key);
        let lease = OpenOptions::new()
            .read(true)
            .write(true)
            .create(true)
            .truncate(false)
            .mode(0o600)
            .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK)
            .open(root.join(format!("{key}.lock")))?;
        ensure!(lease.metadata()?.is_file(), "invalid SDK lock");
        lease.lock_shared()?;
        if repair || !dir.try_exists()? {
            ensure!(
                !offline,
                "no installed SDK for this selection. Connect once to install it"
            );
            lease.unlock()?;
            lease.lock()?;
            if repair || !dir.try_exists()? {
                eprintln!(
                    "Downloading PsiSDK {} for {platform} and compiler packs {}",
                    self.version, self.packs
                );
                let stage = tempfile::tempdir_in(root)?;
                let files = stage.path();
                let bytes =
                    download(&self.version, platform, pin)
                        .await
                        .map_err(|e| match e.downcast::<reqwest::Error>() {
                            Ok(http) => anyhow::Error::new(http.without_url()),
                            Err(e) => e,
                        })?;
                extract(&bytes, pin, files)?;
                drop(bytes);
                let tmp = files.join("installed");
                ensure!(
                    command(&files.join("psidk"))
                        .args(["install", "--dest"])
                        .arg(&tmp)
                        .current_dir(files)
                        .status()?
                        .success(),
                    "PsiSDK install failed. Previous SDK retained"
                );
                verify(&tmp.join("psidk"), pin)?;
                for name in ["LICENSE", "NOTICE.md", "THIRD-PARTY.txt", "README.md"] {
                    fs::rename(files.join(name), tmp.join(format!("native-{name}")))?;
                }
                // Publish an entire validated installation in one rename. Only
                // explicit repair can replace a previously installed directory.
                if repair && dir.try_exists()? {
                    let old = files.join("previous");
                    crate::pside_build::install(&dir, &old)?;
                    if let Err(e) = crate::pside_build::install(&tmp, &dir) {
                        crate::pside_build::install(&old, &dir)?;
                        return Err(e.into());
                    }
                } else {
                    crate::pside_build::install(&tmp, &dir)?;
                }
            }
            lease.unlock()?;
            lease.lock_shared()?;
        }
        ensure!(
            dir.symlink_metadata()?.is_dir(),
            "unexpected link in SDK cache"
        );
        verify(&dir.join("psidk"), pin)
            .context("managed SDK damaged. Use 'clpsi pside sdk repair'")?;
        Ok(Kit {
            dir,
            cache,
            _lease: Some(lease),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn download_is_not_controlled_by_a_network() {
        for bad in [
            "http://github.com/",
            "https://github.com.bad.example/",
            "https://token@github.com/",
            "https://github.com:8443/",
        ] {
            assert!(!allowed(&Url::parse(bad).unwrap()));
        }
        assert!(allowed(
            &Url::parse("https://release-assets.githubusercontent.com/a").unwrap()
        ));
        let tmp = tempfile::tempdir().unwrap();
        let pin = Target {
            bytes: 1,
            archive: "bad".into(),
            executable: "bad".into(),
        };
        assert!(extract(b"!", &pin, tmp.path()).is_err());
        assert_eq!(fs::read_dir(tmp.path()).unwrap().count(), 0);
    }
}
