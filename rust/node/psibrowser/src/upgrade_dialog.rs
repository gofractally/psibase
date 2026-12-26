//! Native release decisions. Only the Mac event loop calls these, never a web
//! message handler. The caller owns the proof, the pin store and policy checks.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Decision {
    Later,
    Approve,
    Automatic,
}

#[cfg(target_os = "macos")]
pub use native::{manage, message, review};

#[cfg(target_os = "macos")]
mod native {
    use super::Decision;
    use crate::deployments::CORE;
    use objc2::{rc::Retained, MainThreadMarker};
    use objc2_app_kit::{
        NSAlert, NSAlertFirstButtonReturn, NSAlertSecondButtonReturn, NSComboBox, NSTextField,
    };
    use objc2_foundation::{NSSize, NSString};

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
                "These apps handle sign-in, permissions and saved credentials. Check these release fingerprints with a source you trust. Future changes require approval.",
                "Trust These Versions",
            )
        } else {
            let explanation = if CORE.contains(&app) {
                "This app helps protect your accounts and saved credentials. Check the new release fingerprint with a source you trust before allowing it to run."
            } else {
                "The new version can use this app’s saved data and permissions. Approve only if you trust this release."
            };
            (
                format!("Approve the {} update on {network}?", name(app)),
                explanation,
                "Approve Update",
            )
        };
        let dialog = alert(mtm, &title, explanation);
        // Keep the full verified identities selectable for independent review.
        let details = match before {
            Some(old) => format!("Previously approved\n{old}\n\nNew release\n{after}"),
            None => after.to_owned(),
        };
        let label = NSTextField::wrappingLabelWithString(&NSString::from_str(&details), mtm);
        label.setSelectable(true);
        label.setPreferredMaxLayoutWidth(480.0);
        let fitted = label.sizeThatFits(NSSize::new(480.0, f64::MAX));
        label.setFrameSize(NSSize::new(480.0, fitted.height.ceil() + 4.0));
        dialog.setAccessoryView(Some(&label));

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

    /// Returns the canonical account candidate and requested automatic update
    /// setting. The caller validates the name and rechecks the current policy.
    pub fn manage(network: &str, entries: &[(String, bool, bool)]) -> Option<(String, bool)> {
        let mtm = MainThreadMarker::new()?;
        let picker = alert(
            mtm,
            &format!("App updates on {network}"),
            "Choose an app to change its update setting, or type an account name to pin an app you haven’t opened. Pinned apps ask before each update.",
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
        let (app, enable) = if let Some((app, auto, allowed)) =
            entries.iter().find(|(app, auto, allowed)| {
                typed == app || typed == choice_label(app, *auto, *allowed)
            }) {
            if !can_automate(app, *allowed) {
                message(
                    &format!("{} requires approval", name(app)),
                    "Automatic updates are unavailable for this app. You’ll be asked before a new version can run.",
                );
                return None;
            }
            (app.as_str(), !*auto)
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
            (typed, false)
        };
        let (title, detail, action) = if enable {
            (
                format!("Allow automatic updates for {app}?"),
                format!("Future eligible versions of {app} on {network} can run with the app’s existing permissions without asking again. You can pin the app again at any time."),
                "Enable Automatic Updates",
            )
        } else {
            (
                format!("Pin {app}?"),
                format!("On {network}, you’ll be asked to approve new versions of {app} before they can run."),
                "Pin App",
            )
        };
        confirm(&alert(mtm, &title, &detail), action).then(|| (app.to_owned(), enable))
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
pub fn review(_: &str, _: &str, _: Option<&str>, _: &str, _: bool, _: bool) -> Decision {
    Decision::Later
}
#[cfg(not(target_os = "macos"))]
pub fn manage(_: &str, _: &[(String, bool, bool)]) -> Option<(String, bool)> {
    None
}
#[cfg(not(target_os = "macos"))]
pub fn message(_: &str, _: &str) {}
