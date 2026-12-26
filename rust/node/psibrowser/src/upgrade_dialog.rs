//! Native release decisions. Only the Mac event loop calls these, never a web
//! message handler. The caller owns the proof, the pin store and policy checks.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Decision {
    Later,
    Approve,
    Automatic,
}

#[cfg(target_os = "macos")]
pub use native::{authorize, manage, message, review};

#[cfg(target_os = "macos")]
mod native {
    use super::Decision;
    use crate::{
        deployments::{Check, CORE},
        owner_approval::{Owner, Pending, Signed},
        owner_key,
    };
    use objc2::{rc::Retained, MainThreadMarker};
    use objc2_app_kit::{
        NSAlert, NSAlertFirstButtonReturn, NSAlertSecondButtonReturn, NSComboBox,
        NSModalResponseOK, NSOpenPanel, NSTextField,
    };
    use objc2_foundation::{NSSize, NSString};
    use psibase::files_format as files;
    use std::{fs::OpenOptions, io::Read, os::unix::fs::OpenOptionsExt};
    use zeroize::Zeroizing;

    fn alert(mtm: MainThreadMarker, title: &str, body: &str) -> Retained<NSAlert> {
        let dialog = NSAlert::new(mtm);
        dialog.setMessageText(&NSString::from_str(title));
        dialog.setInformativeText(&NSString::from_str(body));
        dialog
    }

    // Never give the approval action the default Return key equivalent.
    // Only a deliberate choice of the second button can grant trust.
    fn confirm(dialog: &NSAlert, action: &str) -> bool {
        dialog
            .addButtonWithTitle(&NSString::from_str("Not Now"))
            .setKeyEquivalent(&NSString::from_str("\x1b"));
        dialog
            .addButtonWithTitle(&NSString::from_str(action))
            .setKeyEquivalent(&NSString::from_str(""));
        dialog.runModal() == NSAlertSecondButtonReturn
    }

    pub fn message(title: &str, body: &str) {
        if let Some(mtm) = MainThreadMarker::new() {
            alert(mtm, title, body).runModal();
        }
    }

    fn name(app: &str) -> &str {
        match app {
            "vault" => "Vault",
            "home" => "Home",
            "supervisor" => "Supervisor",
            "common-api" => "Common API",
            _ => app,
        }
    }

    fn can_automate(app: &str, allowed: bool) -> bool {
        allowed && !CORE.contains(&app)
    }

    fn details(mtm: MainThreadMarker, dialog: &NSAlert, text: &str, width: f64) {
        let label = NSTextField::wrappingLabelWithString(&NSString::from_str(text), mtm);
        label.setSelectable(true);
        label.setPreferredMaxLayoutWidth(width);
        let fitted = label.sizeThatFits(NSSize::new(width, f64::MAX));
        label.setFrameSize(NSSize::new(width, fitted.height.ceil() + 4.0));
        dialog.setAccessoryView(Some(&label));
    }

    const CANCELLED: &str = "Update approval cancelled.";

    // Both inputs are tiny. Read from one verified file descriptor without a
    // buffered reader, reallocations, or including a private path in errors.
    fn choose_file(
        mtm: MainThreadMarker,
        title: &str,
        prompt: &str,
        action: &str,
    ) -> Check<Zeroizing<Vec<u8>>> {
        const MAX: u64 = 16 * 1024;
        const INVALID: &str = "Choose a regular file no larger than 16 KiB.";
        const FAILED: &str = "Could not read the selected file.";
        let panel = NSOpenPanel::openPanel(mtm);
        panel.setTitle(Some(&NSString::from_str(title)));
        panel.setMessage(Some(&NSString::from_str(prompt)));
        panel.setPrompt(Some(&NSString::from_str(action)));
        panel.setCanChooseFiles(true);
        panel.setCanChooseDirectories(false);
        panel.setAllowsMultipleSelection(false);
        panel.setResolvesAliases(false);
        panel.setCanDownloadUbiquitousContents(false);
        if panel.runModal() != NSModalResponseOK {
            return Err(CANCELLED.into());
        }
        let path = panel
            .URL()
            .filter(|url| url.isFileURL())
            .and_then(|url| url.to_file_path())
            .ok_or(INVALID)?;
        let mut file = OpenOptions::new()
            .read(true)
            .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK | libc::O_NOCTTY)
            .open(path)
            .map_err(|_| FAILED)?;
        let meta = file.metadata().map_err(|_| FAILED)?;
        if !meta.is_file() || !(1..=MAX).contains(&meta.len()) {
            return Err(INVALID.into());
        }
        let len = meta.len() as usize;
        let mut bytes = Zeroizing::new(vec![0; len + 1]);
        file.read_exact(&mut bytes[..len]).map_err(|_| FAILED)?;
        if file.read(&mut bytes[len..]).map_err(|_| FAILED)? != 0 {
            return Err("The selected file changed while being read.".into());
        }
        bytes.truncate(len);
        Ok(bytes)
    }

    /// The retained native request determines the signed message. A page can
    /// neither supply the owner descriptor nor choose the signing method.
    pub fn authorize(
        p: &Pending,
        automatic: bool,
        network: &str,
        initial_realm: Option<&str>,
    ) -> Check<Signed> {
        let mtm = MainThreadMarker::new().ok_or("Owner approval requires the main thread.")?;
        let owner: Owner = match &p.owner {
            Some(owner) => owner.clone(),
            None => {
                let bytes = choose_file(
                    mtm,
                    "Choose your public owner record",
                    &format!("Select the public owner JSON exported over a trusted node socket for {}. Keep your private key separate.", p.authority),
                    "Review Owner",
                )?;
                serde_json::from_slice(&bytes)
                    .map_err(|_| "Expected a public owner JSON record.")?
            }
        };
        // Pending::sign validates the owner, scope and transition before it
        // calls this closure, then verifies the signature before returning.
        p.sign(owner.clone(), automatic, |message| {
            let key = owner.key()?;
            let fingerprint = files::hex(&files::sha256(&key));
            let intent = &p.intent;
            let policy = if automatic {
                "Enable automatic updates. Future eligible releases of this app can run without another approval."
            } else {
                "Only this release is approved. Future updates require approval."
            };
            let instruction = if p.owner.is_none() {
                "This account will authorize future updates on this network. Check its fingerprint against a trusted source before signing."
            } else {
                "Check the owner and release fingerprints before signing."
            };
            let dialog = alert(
                mtm,
                &format!("Sign the {} update?", name(&intent.app)),
                &format!("{instruction}\n\n{policy}"),
            );
            let info = format!(
                "Owner   {}   ·   {}   ·   key sequence {}\nOwner key SHA-256\n{fingerprint}\n\n\
                 Network   {}\nChain ID\n{}\n\n\
                 App   {}   ·   approval #{}\nCurrent release\n{}\nProposed release\n{}\n\
                 Protected release set after approval\n{}",
                owner.account, owner.verifier, owner.seq, owner.authority, owner.chain,
                intent.app, intent.counter, intent.from, intent.to, intent.core,
            );
            details(mtm, &dialog, &info, 540.0);
            dialog.addButtonWithTitle(&NSString::from_str("Cancel"))
                .setKeyEquivalent(&NSString::from_str("\r"));
            dialog.addButtonWithTitle(&NSString::from_str("Sign with Key File…"))
                .setKeyEquivalent(&NSString::from_str(""));
            #[cfg(not(any(test, feature = "pside-webkit-test")))]
            if owner.verifier == "verify-k1" {
                dialog.addButtonWithTitle(&NSString::from_str("Sign with Mac Passkey…"))
                    .setKeyEquivalent(&NSString::from_str(""));
            }
            #[cfg(any(test, feature = "pside-webkit-test"))]
            let _ = (network, initial_realm);
            let selection = dialog.runModal();
            #[cfg(not(any(test, feature = "pside-webkit-test")))]
            if selection == objc2_app_kit::NSAlertThirdButtonReturn && owner.verifier == "verify-k1" {
                return crate::hosted_passkeys::approve_owner(network, initial_realm, &owner, message);
            }
            if selection != NSAlertSecondButtonReturn {
                return Err(CANCELLED.into());
            }
            let bytes = choose_file(
                mtm,
                "Sign with your owner key",
                &format!("Choose the unencrypted PKCS#8 PEM or DER owner key for {} on {}. PsiDE signs locally, outside the app.", owner.account, owner.authority),
                "Sign Update",
            )?;
            owner_key::sign_file(&owner.verifier, &key, message, &bytes)
        })
    }

    pub fn review(
        network: &str,
        app: &str,
        before: Option<&str>,
        after: &str,
        allow_automatic: bool,
        initial: bool,
    ) -> Decision {
        let Some(mtm) = MainThreadMarker::new() else {
            return Decision::Later;
        };
        let (title, explanation, action) = if initial {
            (
                format!("Trust {} on {network}?", name(app)),
                "These apps handle sign-in, permissions and saved credentials. Check these release fingerprints with a source you trust. Future changes require your owner signature.",
                "Trust These Versions",
            )
        } else {
            let explanation = if app == "vault" {
                "Vault will start in a fresh browser profile for this network. Saved sessions, local projects and credentials stay in the previous profile. Export local work before continuing. Never enter an owner key or recovery phrase on a web page."
            } else if CORE.contains(&app) {
                "This app helps protect your accounts and saved credentials. Check the new release fingerprint with a source you trust before allowing it to run."
            } else {
                "The new version can use this app’s saved data and permissions. Approve only if you trust this release."
            };
            (
                format!("Approve the {} update on {network}?", name(app)),
                explanation,
                "Review and Sign…",
            )
        };
        let dialog = alert(mtm, &title, explanation);
        // Keep the full verified identities selectable for independent review.
        let releases = match before {
            Some(old) => format!("Previously approved\n{old}\n\nNew release\n{after}"),
            None => after.to_owned(),
        };
        details(mtm, &dialog, &releases, 480.0);

        let automatic = !initial && can_automate(app, allow_automatic);
        if automatic {
            dialog.setShowsSuppressionButton(true);
            if let Some(check) = dialog.suppressionButton() {
                check.setTitle(&NSString::from_str("Enable automatic updates for this app"));
                check.setState(0);
            }
        }

        if !confirm(&dialog, action) {
            Decision::Later
        } else if automatic
            && dialog
                .suppressionButton()
                .is_some_and(|check| check.state() == 1)
        {
            Decision::Automatic
        } else {
            Decision::Approve
        }
    }

    fn choice_label(app: &str, automatic: bool, allowed: bool) -> String {
        let state = if !can_automate(app, allowed) {
            "Approval required"
        } else if automatic {
            "Automatic updates"
        } else {
            "Pinned"
        };
        format!("{app}   ·   {state}")
    }

    /// The menu can always tighten policy. Enabling unattended changes
    /// requires an owner signature over a specific eligible update.
    pub fn manage(network: &str, entries: &[(String, bool, bool)]) -> Option<String> {
        let mtm = MainThreadMarker::new()?;
        let picker = alert(
            mtm,
            &format!("App updates on {network}"),
            "Choose an app to check or pin it, or type an account name. You can allow automatic updates when you sign an eligible update.",
        );
        let apps = NSComboBox::new(mtm);
        apps.setCompletes(false);
        apps.setPlaceholderString(Some(&NSString::from_str(
            "Choose an app or type its account name",
        )));
        apps.setFrameSize(NSSize::new(380.0, 28.0));
        for (app, auto, allowed) in entries {
            let title = NSString::from_str(&choice_label(app, *auto, *allowed));
            // SAFETY: This editable combo box uses plain NSString values.
            unsafe { apps.addItemWithObjectValue(&title) };
        }
        picker.setAccessoryView(Some(&apps));
        picker.addButtonWithTitle(&NSString::from_str("Continue"));
        picker.addButtonWithTitle(&NSString::from_str("Cancel"));
        picker.window().setInitialFirstResponder(Some(&apps));
        if picker.runModal() != NSAlertFirstButtonReturn {
            return None;
        }
        let text = apps.stringValue().to_string();
        let typed = text.trim();
        let app = if let Some((app, auto, allowed)) = entries.iter().find(|(app, auto, allowed)| {
            typed == app || typed == choice_label(app, *auto, *allowed)
        }) {
            if !can_automate(app, *allowed) {
                message(
                    &format!("{} requires approval", name(app)),
                    "Automatic updates are unavailable for this app. You’ll be asked before a new version can run.",
                );
                return None;
            }
            if !auto {
                message(&format!("{} is pinned", name(app)),
                    "To allow automatic updates, select that option the next time you sign an eligible update for this app.");
                return None;
            }
            app.as_str()
        } else {
            if typed.is_empty()
                || typed.len() > 28
                || !typed.bytes().all(|c| {
                    c.is_ascii_lowercase() || c.is_ascii_digit() || matches!(c, b'-' | b'+')
                })
            {
                message(
                    "Enter an app account",
                    "Use the account name on this network, such as tokens.",
                );
                return None;
            }
            typed
        };
        confirm(
            &alert(
                mtm,
                &format!("Pin {app}?"),
                &format!(
                    "On {network}, future updates to {app} will require your owner signature."
                ),
            ),
            "Pin App",
        )
        .then(|| app.to_owned())
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        #[test]
        fn a_worker_cannot_request_native_approval() {
            std::thread::spawn(|| {
                assert_eq!(
                    review("test", "vault", Some("old"), "new", true, false),
                    Decision::Later
                );
                assert_eq!(manage("test", &[("tokens".into(), false, true)]), None);
            })
            .join()
            .unwrap();
        }

        #[test]
        fn protected_apps_never_offer_automatic_updates() {
            for app in CORE {
                assert!(!can_automate(app, true));
                assert!(choice_label(app, true, true).ends_with("Approval required"));
            }
            assert!(!can_automate("tokens", false));
            assert!(can_automate("tokens", true));
            assert!(choice_label("tokens", false, true).ends_with("Pinned"));
        }
    }
}

#[cfg(not(target_os = "macos"))]
pub fn authorize(
    _: &crate::owner_approval::Pending,
    _: bool,
    _: &str,
    _: Option<&str>,
) -> crate::deployments::Check<crate::owner_approval::Signed> {
    Err("Native owner approval is unavailable on this platform.".into())
}
#[cfg(not(target_os = "macos"))]
pub fn review(_: &str, _: &str, _: Option<&str>, _: &str, _: bool, _: bool) -> Decision {
    Decision::Later
}
#[cfg(not(target_os = "macos"))]
pub fn manage(_: &str, _: &[(String, bool, bool)]) -> Option<String> {
    None
}
#[cfg(not(target_os = "macos"))]
pub fn message(_: &str, _: &str) {}
