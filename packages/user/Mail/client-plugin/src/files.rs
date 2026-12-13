//! THE ACCOUNT'S FILES, as ChainMail uses them: the room there is, what
//! to ask for, and every refusal of Files in words a person can act on.
//!
//! ChainMail keeps attachments (sealed chunks) in its folder of the
//! account's Files, under the quota the person gave it. It looks at the
//! room BEFORE it writes, so that nobody pays for a transaction that is
//! refused, and it never shows Files' own abort text.
//!
//! WHAT FILES CANNOT DO TODAY: an app can ask for its FIRST grant
//! (`app_request`: the question is Files' own), but with a grant of any
//! size the same call asks nothing, and only Files' own page may change
//! a quota (`app_set_quota`). So where a grant is too small ChainMail
//! says how much more it needs and sends the person to Files, one press.

use ipfs_client_api::apps::{self as files, Usage};
use mail_client_api::{self as api, failure};
use psibase_client_plugin::{self as pcp, kind, Error, Remote, Result};

pub const FILES: &str = "ipfs";
const MIB: u64 = 1 << 20;
/// A first grant is asked for in steps of this, and is at least [`FIRST`].
pub const STEP: u64 = 8 * MIB;
pub const FIRST: u64 = 16 * MIB;

/// What there is room for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Room {
    Fits,
    /// There is no grant yet: ask for this many bytes.
    Ask(u64),
    /// The grant is too small by this many bytes.
    Short(u64),
}

/// What to ask for where `need` bytes are to be kept and `used` are: what is needed, rounded up; never "unlimited".
pub fn ask_for(used: u64, need: u64) -> u64 {
    ((used + need).div_ceil(STEP) * STEP).max(FIRST)
}

pub fn room(usage: &Usage, need: u64) -> Room {
    if !usage.granted {
        return Room::Ask(ask_for(usage.used, need));
    }
    match (usage.used + need).saturating_sub(usage.quota) {
        0 => Room::Fits,
        more => Room::Short(more),
    }
}

/// `1.5 MB`, `300 KB`: rounded UP, so that what is asked for is enough.
pub fn size(bytes: u64) -> String {
    match bytes {
        0..=1023 => format!("{bytes} bytes"),
        1024..=1_048_575 => format!("{} KB", bytes.div_ceil(1024)),
        _ if bytes % MIB == 0 => format!("{} MB", bytes / MIB),
        _ => format!("{}.{} MB", bytes / MIB, ((bytes % MIB) * 10).div_ceil(MIB).min(9)),
    }
}

/// A failure of one of ChainMail's own kinds (`mail_client_api::failure`): the text begins with it, and the
/// page reads it there (the host's kinds are the host's own list).
fn own(kind: &str, text: String) -> Error {
    Error::new(format!("{kind}: {text}"))
}

/// The kind of a failure of ChainMail's own, and its sentence.
pub fn parts(error: &Error) -> (&str, &str) {
    match error.text().split_once(": ") {
        Some((first, rest)) if failure::ALL.contains(&first) => (first, rest),
        _ => ("", error.text()),
    }
}

pub fn short(more: u64, what: &str) -> Error {
    own(failure::FILES_FULL, format!("ChainMail needs {} more of your Files to keep {what}. Give it more space in Files, then try again.", size(more)))
}

/// A refusal of Files, in ChainMail's words. `need`: the bytes that were to be kept; `what`: "this attachment".
pub fn plain(error: Error, usage: &Usage, need: u64, what: &str) -> Error {
    let text = error.text().to_string();
    let has = |words: &str| text.contains(words);
    // (The node's own words go to the log, for whoever looks into it; the person reads ChainMail's.)
    pcp::log(&format!("mail: Files refused {what} ({}): {text}", error.kind()));
    match error.kind() {
        kind::NEEDS_USER => own(failure::FILES_ASKED, format!("Files is asking whether ChainMail may keep files for you. Answer there, then add {what} again.")),
        kind::DECLINED => own(failure::FILES_DECLINED, format!("You did not let ChainMail keep files for you, so it cannot keep {what}. You can allow it again in Files, under Apps.")),
        kind::NOT_SIGNED_IN => Error::of(kind::NOT_SIGNED_IN, "Sign in to attach a file."),
        _ if has("over the quota") => short((usage.used + need).saturating_sub(usage.quota).max(1), what),
        _ if has("has no grant") || has("did not let") => own(failure::FILES_DECLINED, format!("ChainMail is not allowed to keep files for you now, so it cannot keep {what}. You can allow it again in Files, under Apps.")),
        _ if has("at most 1,048,576") || has("larger than an app's folder") => Error::new(format!("A piece of {what} is larger than Files takes in one piece. This is a fault of ChainMail's: nothing was sent.")),
        // (The resource service's own refusal comes as the chain's sentence, not yet as the kind: both are read.)
        _ if error.kind() == kind::OUT_OF_FUEL || has("insufficient resource balance") => Error::of(kind::OUT_OF_FUEL, format!("Your account has too little fuel to keep {what} now (a file costs fuel for every megabyte). Nothing was sent.")),
        _ => Error::new(format!("Files could not keep {what} just now. Nothing was sent; try again in a moment.")),
    }
}

fn proxy() -> files::api::Proxy<Remote> {
    files::api::Proxy(Remote::new(FILES).timeout(0))
}

/// What ChainMail uses of the room the person gave it. Asks nobody.
pub async fn usage() -> Result<Usage> {
    proxy().app_usage(files::tier::FILES).await.map_err(|error| plain(error, &Usage::default(), 0, "your mail's files"))
}

pub fn space_of(usage: &Usage) -> api::Space {
    api::Space { granted: usage.granted, quota: usage.quota, used: usage.used }
}

/// Makes sure `need` more bytes fit BEFORE anything is written: asks for a first grant (Files' own question)
/// where there is none; says how much is missing where the grant is too small.
pub async fn make_room(need: u64, what: &str) -> Result<Usage> {
    let now = usage().await?;
    match room(&now, need) {
        Room::Fits => Ok(now),
        Room::Ask(bytes) => {
            let granted = proxy().app_request(files::tier::FILES, bytes).await.map_err(|error| plain(error, &now, need, what))?;
            // (The person may have given less than was asked for.)
            match room(&granted, need) {
                Room::Fits => Ok(granted),
                Room::Short(more) => Err(short(more, what)),
                Room::Ask(_) => Err(plain(Error::of(kind::DECLINED, ""), &granted, need, what)),
            }
        }
        Room::Short(more) => Err(short(more, what)),
    }
}

/// A file of ChainMail's folder in the account's own Files. None: it is not there. Asks nobody.
pub async fn read(path: &str) -> Result<Option<Vec<u8>>> {
    proxy().app_read(path.to_string()).await
}

/// One file of ChainMail's folder: one transaction. A refusal is in ChainMail's words.
pub async fn write(path: String, bytes: Vec<u8>, usage: &Usage, need: u64, what: &str) -> Result<()> {
    proxy().app_write(path, bytes).await.map_err(|error| plain(error, usage, need, what))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_is_asked_for_is_what_is_needed_rounded_up_and_never_without_end() {
        assert_eq!(ask_for(0, 1), FIRST);
        assert_eq!(ask_for(0, 4 * MIB), FIRST);
        assert_eq!(ask_for(15 * MIB, 4 * MIB), 24 * MIB);
        assert_eq!(ask_for(0, 100 * MIB + 1), 104 * MIB);
        assert_eq!(room(&Usage { granted: false, quota: 0, used: 0 }, MIB), Room::Ask(FIRST));
        assert_eq!(room(&Usage { granted: true, quota: MIB, used: 0 }, MIB), Room::Fits);
        assert_eq!(room(&Usage { granted: true, quota: MIB, used: 1 }, MIB), Room::Short(1));
        assert_eq!(room(&Usage { granted: true, quota: MIB, used: MIB }, 4 * MIB + 64), Room::Short(4 * MIB + 64));
    }

    #[test]
    fn sizes_round_up() {
        assert_eq!(size(700), "700 bytes");
        assert_eq!(size(1025), "2 KB");
        assert_eq!(size(4 * MIB), "4 MB");
        assert_eq!(size(4 * MIB + 64), "4.1 MB");
        assert_eq!(size(2 * MIB - 1), "1.9 MB");
    }

    #[test]
    fn every_refusal_of_files_is_said_in_plain_words_and_never_as_it_came() {
        let usage = Usage { granted: true, quota: 2 * MIB, used: MIB + MIB / 2 };
        let said = |error: Error| plain(error, &usage, MIB, "this attachment");
        let raw = [
            Error::new("Transaction error: service 'ipfs' aborted with message: that would take the app's folder over the quota you gave it"),
            Error::new("Transaction error: service 'ipfs' aborted with message: that app has no grant to store in your files"),
            Error::of(kind::DECLINED, "you did not let mail keep files for you"),
            Error::needs_user("ipfs", "grant-mail", "whether mail may keep files for you is yours to decide, in Files"),
            Error::new("a file of an app's folder is at most 1,048,576 bytes, for now"),
            Error::new("Transaction error: not enough resources"),
            Error::new("something nobody thought of"),
        ];
        let kinds = [failure::FILES_FULL, failure::FILES_DECLINED, failure::FILES_DECLINED, failure::FILES_ASKED, "", "", ""];
        for (error, kind) in raw.into_iter().zip(kinds) {
            let plain = said(error);
            assert_eq!(parts(&plain).0, kind, "{}", plain.text());
            for word in ["aborted", "service '", "Transaction error", "quota you gave", "grant-mail", "setAppPath"] {
                assert!(!plain.text().contains(word), "{}", plain.text());
            }
        }
        assert_eq!(parts(&said(Error::new("… over the quota you gave it"))).1, "ChainMail needs 512 KB more of your Files to keep this attachment. Give it more space in Files, then try again.");
    }
}
