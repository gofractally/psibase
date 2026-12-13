//! PsiTube's records, for PSITUBE'S OWN PAGE AND ITS TERMINAL VIEW and
//! for nobody else (`../../DESIGN.md`, 2).
//!
//! No other app's page or plugin is answered: an action here spends the
//! person's money and publishes in their name, and a read says what they
//! may see. A plugin's action names no service: the host stamps the
//! calling plugin's own.
//!
//! WHAT IS NOT HERE YET: a video's bytes. `block(video, cid)`, the one
//! call by which a page is handed a block of a video from a host
//! (`DESIGN.md`, 3.2), and storing an upload, come with the plugin's
//! store.

use psibase_client_plugin::interface;
use psio::{JsonText, PsszPack, PsszUnpack, ToPsszSchema};

pub const SERVICE: &str = "psitube";

/// A content id: 36 bytes.
pub const CID_LEN: usize = 36;
pub const MAX_TITLE: usize = 200;
pub const MAX_HOSTS: usize = 4;
/// The most videos one page of a list holds.
pub const MAX_PAGE: usize = 50;
/// The read levels, as a host keeps them.
pub const PUBLIC: u8 = 1;
pub const SIGNED_IN: u8 = 2;
pub const LIST: u8 = 3;

/// A video's record: everything a page needs to start it.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct Video {
    pub id: u64,
    pub owner: String,
    pub title: String,
    /// The manifest block's content id, 36 bytes: from it every other
    /// block of the video is checked.
    pub manifest: Vec<u8>,
    /// 36 bytes, or empty: none.
    pub thumbnail: Vec<u8>,
    pub description: Vec<u8>,
    /// The hosts' accounts, the uploader's first. AS THE OWNER SAID IT:
    /// verify a host against the registry before reaching it.
    pub hosts: Vec<String>,
    pub duration_ms: u32,
    pub width: u16,
    pub height: u16,
    pub bytes: u64,
    /// 1 anyone, 2 anyone signed in, 3 listed. What the owner says it
    /// set at the host; the host decides.
    pub read: u8,
    /// Seconds since 1970.
    pub published: u32,
}

/// Some videos, the newest first.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct Videos {
    pub videos: Vec<Video>,
    /// What to pass as `before` for the next (older) page; 0: that was the last.
    pub next: u64,
}

/// What a video is published with.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct NewVideo {
    pub title: String,
    pub manifest: Vec<u8>,
    pub thumbnail: Vec<u8>,
    pub description: Vec<u8>,
    pub hosts: Vec<String>,
    pub duration_ms: u32,
    pub width: u16,
    pub height: u16,
    pub bytes: u64,
    pub read: u8,
}

interface! {
    pub trait Api = "psitube" {
        fn login(user: String, service: String, chain: String);

        // ---- reads ----
        /// One video's record. None: there is none, or it is not the
        /// signed-in account's to read (answered alike).
        fn video(id: u64) -> Option<Video>;
        /// A channel's videos (`owner` empty: the signed-in account's
        /// own), the newest first, at most `MAX_PAGE`; `before`: a
        /// page's `next`, or 0 for the newest.
        fn channel(owner: String, before: u64) -> Videos;
        /// The latest videos of every channel, the newest first.
        fn latest(before: u64) -> Videos;

        // ---- actions: each one transaction of the signed-in account; each answers its id ----
        /// Publishes a video whose blocks are stored and whose read
        /// level is set at `hosts`. THE ONE TRANSACTION A PERSON SIGNS
        /// TO PUBLISH.
        fn publish(video: NewVideo) -> String;
        /// Changes what is said of the account's own video.
        fn edit(id: u64, title: String, thumbnail: Vec<u8>, description: Vec<u8>, read: u8) -> String;
        /// Removes the account's own record. Its blocks at the host are not touched.
        fn remove(id: u64) -> String;
    }
}
