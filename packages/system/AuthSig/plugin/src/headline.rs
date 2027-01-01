//! What one of auth-sig's own actions says where a person approves it
//! (the auth plugin contract's `render`). It needs no host and no
//! generated binding, so `tests/headline.rs` asks it directly.

use psibase::MethodNumber;

/// auth-sig's methods that have a sentence, each in the service's own
/// spelling, and the sentence: at most 60 characters.
pub const OWN: [(&str, &str); 16] = [
    ("setActive", "Replace the sign-in key"),
    ("setKeys", "Set the owner key and the sign-in key"),
    (
        "requestOwnerChange",
        "Ask for a new owner key (after the wait)",
    ),
    (
        "requestPartnerChange",
        "Ask for another recovery partner (after the wait)",
    ),
    (
        "requestDelays",
        "Ask for other wait lengths (after the wait)",
    ),
    ("pause", "Pause the account"),
    ("freeze", "Freeze the account"),
    ("proposeRecovery", "Ask the recovery partner for new keys"),
    (
        "confirm",
        "Confirm an account's pending change, as its partner",
    ),
    (
        "reject",
        "Reject an account's pending change, as its partner",
    ),
    ("endPause", "End an account's pause, as its partner"),
    ("unfreeze", "Release a frozen account, as its partner"),
    ("unfreezeWith", "Release a frozen account, as its partner"),
    (
        "rejectRecovery",
        "Drop an account's recovery request, as its partner",
    ),
    ("newAccount", "Create an account"),
    ("refresh", "Read an account's state again"),
];

/// What one of auth-sig's own actions says, in at most 60 characters.
///
/// A METHOD IS TOLD BY ITS NUMBER, as the chain tells it, never by the
/// letters of its name. An action a plugin is about to send may name its
/// method in the service's spelling ("setActive"); one whose method was
/// carried as its number names it as the number spells it, in small
/// letters ("setactive"), and so does an action read back from the chain.
/// They are one method where their numbers are the same, and they say the
/// same sentence. A method that has no sentence is shown as it came.
pub fn own_headline(method: &str) -> String {
    let number = MethodNumber::from(method);
    OWN.iter()
        .find(|(name, _)| MethodNumber::from(*name) == number)
        .map_or_else(
            || format!("auth-sig · {}", method.chars().take(40).collect::<String>()),
            |(_, says)| says.to_string(),
        )
}
