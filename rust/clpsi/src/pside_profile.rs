use anyhow::{ensure, Context, Result};
use serde_json::Value;
use std::{fs, path::Path, process::Command};

#[derive(clap::Args, Default)]
pub(super) struct Selection {
    #[arg(long, value_name = "PROFILE", value_parser = ["debug", "release"], help = "Select the build profile, or require this profile when verifying")]
    profile: Option<String>,
}

pub(super) fn require_support(sdk: &Path) -> Result<()> {
    ensure!(
        sdk.join("build-profiles.mjs")
            .symlink_metadata()
            .is_ok_and(|m| m.is_file()),
        "this SDK lacks build profile support. Select a profile-aware PsiDE SDK"
    );
    Ok(())
}

impl Selection {
    pub(super) fn forward(
        &self,
        command: &mut Command,
        sdk: &Path,
        configured: bool,
    ) -> Result<()> {
        if self.profile.is_some() || configured {
            require_support(sdk)?;
        }
        if let Some(profile) = &self.profile {
            command.arg("--profile").arg(profile);
        }
        Ok(())
    }

    pub(super) fn check_output(&self, output: &Path, configured: bool) -> Result<()> {
        let path = output.join("build-profile.json");
        if !path.try_exists()? {
            ensure!(
                !configured && self.profile.as_deref() != Some("debug"),
                "the SDK omitted the requested build profile"
            );
            return Ok(());
        }
        let meta = path.symlink_metadata()?;
        ensure!(
            meta.is_file() && meta.len() <= 256,
            "invalid build profile file"
        );
        let marker: Value =
            serde_json::from_slice(&fs::read(&path)?).context("reading the SDK's build profile")?;
        ensure!(
            marker["format"] == 1 && self.matches(&marker, true),
            "the SDK produced a different or invalid build profile"
        );
        Ok(())
    }

    pub(super) fn matches(&self, profile: &Value, recorded: bool) -> bool {
        match profile["name"].as_str() {
            Some(name @ ("debug" | "release")) => self.profile.as_deref().is_none_or(|p| p == name),
            _ => self.profile.is_none() && !recorded && profile.is_null(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pside_build::Scratch;
    use serde_json::json;

    #[test]
    fn old_sdk_rejects_explicit_and_configured_profiles() {
        let sdk = Scratch::new(&std::env::temp_dir()).unwrap();
        let mut command = Command::new("node");
        let default = Selection::default();
        let selected = Selection {
            profile: Some("debug".into()),
        };
        assert!(default.forward(&mut command, &sdk.0, false).is_ok());
        assert!(default.forward(&mut command, &sdk.0, true).is_err());
        assert!(selected.forward(&mut command, &sdk.0, false).is_err());
        assert_eq!(command.get_args().count(), 0);
        fs::write(sdk.0.join("build-profiles.mjs"), "").unwrap();
        selected.forward(&mut command, &sdk.0, false).unwrap();
        assert_eq!(
            command.get_args().collect::<Vec<_>>(),
            ["--profile", "debug"]
        );
    }

    #[test]
    fn build_and_verify_fail_if_the_sdk_ignores_the_request() {
        let out = Scratch::new(&std::env::temp_dir()).unwrap();
        let marker = out.0.join("build-profile.json");
        let default = Selection::default();
        let debug = Selection {
            profile: Some("debug".into()),
        };
        let release = Selection {
            profile: Some("release".into()),
        };
        assert!(default.check_output(&out.0, false).is_ok());
        assert!(default.check_output(&out.0, true).is_err());
        assert!(release.check_output(&out.0, false).is_ok());
        assert!(debug.check_output(&out.0, false).is_err());
        let selected = json!({"format":1,"name":"debug","optLevel":"0"});
        fs::write(&marker, selected.to_string()).unwrap();
        assert!(debug.check_output(&out.0, false).is_ok());
        assert!(default.check_output(&out.0, true).is_ok());
        assert!(release.check_output(&out.0, false).is_err());
        assert!(default.matches(&selected, true));
        assert!(!release.matches(&selected, true));
        assert!(!release.matches(&Value::Null, false));
        assert!(!default.matches(&Value::Null, true));
        assert!(default.matches(&Value::Null, false));
        fs::write(&marker, [b' '; 257]).unwrap();
        assert!(default.check_output(&out.0, true).is_err());
        fs::write(&marker, r#"{"format":1,"name":"other"}"#).unwrap();
        assert!(default.check_output(&out.0, true).is_err());
    }
}
