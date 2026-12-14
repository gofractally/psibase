//! PsiTube's records, for PSITUBE'S OWN PAGE AND ITS TERMINAL VIEW and
//! for nobody else (`../../DESIGN.md`, 2).
//!
//! No other app's page or plugin is answered: an action here spends the
//! person's money and publishes in their name, and a read says what they
//! may see. A plugin's action names no service: the host stamps the
//! calling plugin's own.
//!
//! A VIDEO'S BYTES reach the page by `play` (the playlist of a manifest
//! the plugin read from the host and checked) and `block` (one block
//! that manifest names, checked against its id): `DESIGN.md`, 3.2.
//!
//! WHAT IS NOT HERE YET: storing an upload.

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

/// A video opened for playing: its manifest was read from a host that
/// was verified against the registry, and checked against the record.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct Playing {
    /// The HLS media playlist of the first rendition. Every address in
    /// it is `<origin>/_block/<content id>`, and names a block that
    /// `block` answers.
    pub playlist: String,
    /// The host the blocks come from: its account, and the domain it was
    /// reached at.
    pub host: String,
    pub domain: String,
    /// How many media segments the playlist has, and their bytes.
    pub segments: u32,
    pub bytes: u64,
}

/// A host, and the domain it is reached at (the first it registered).
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct HostAt {
    pub account: String,
    pub domain: String,
}

/// A prepared video whose blocks a host now keeps for the account, as
/// its checked manifest says it: what `publish` is then given.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct Stored {
    /// The manifest block's content id, 36 bytes.
    pub manifest: Vec<u8>,
    pub duration_ms: u32,
    pub width: u16,
    pub height: u16,
    /// The media's bytes (the first rendition's segments; an init's size is not in a manifest).
    pub bytes: u64,
    /// How many blocks were adopted, the manifest's own among them.
    pub blocks: u32,
}

/// One segment a cutter made, by the id `upload_block` answered for it.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct Piece {
    pub cid: Vec<u8>,
    pub duration_ms: u32,
}

/// What a cutter says of the video it cut and stored block by block:
/// the plugin writes the manifest from it (`upload_manifest`).
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct Cut {
    /// As a playlist says them: "avc1.64001f,mp4a.40.2".
    pub codecs: String,
    pub width: u16,
    pub height: u16,
    /// The init block's id.
    pub init: Vec<u8>,
    /// The segments in playing order.
    pub segments: Vec<Piece>,
}

/// The most blocks one upload holds before it is adopted.
pub const MAX_UPLOAD_BLOCKS: usize = 4096;

/// The most a sealed settings file is.
pub const MAX_SETTINGS: usize = 4096;
/// The settings file's name in the app's folder of the account's files.
pub const SETTINGS_FILE: &str = "settings";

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

        // ---- a video's bytes ----
        /// Opens a video for playing by the page at `origin` (the page's
        /// own `location.origin`: a scheme, a host, a port).
        fn play(video: u64, origin: String) -> Playing;
        /// One block of a video that `play` opened: an init or a segment
        /// THE CHECKED MANIFEST NAMES, and no other id. The bytes are
        /// the block the id names, or the call fails.
        fn block(video: u64, cid: Vec<u8>) -> Vec<u8>;
        /// The host's pass to the network's tracker for the video (good
        /// once, for seconds), as the text a socket's address carries.
        /// The page asks only when the person turned sharing on.
        fn swarm_pass(video: u64) -> String;

        // ---- the person's settings: a sealed file in the account's own files ----
        /// The sealed settings (the page seals and opens them with the
        /// vault). None: none were written.
        fn settings_read() -> Option<Vec<u8>>;
        fn settings_write(bytes: Vec<u8>);

        // ---- actions: each one transaction of the signed-in account; each answers its id ----
        // ---- a video already prepared (cut into blocks, with its manifest) ----
        /// The signed-in account's own hosts (its list in the registry)
        /// that have a domain: where it may keep a video.
        fn my_hosts() -> Vec<HostAt>;
        /// The hosts a video's record names that are registered with a
        /// domain, in the record's order. Nothing is asked of any host.
        fn where_kept(video: u64) -> Vec<HostAt>;
        /// Stores one block of a prepared video (an init, a segment or
        /// the manifest: at most one block's size) at `host`, one of the
        /// account's own hosts: its content id. Stored is not kept: a
        /// block no root names goes after the host's window.
        fn upload_block(host: String, bytes: Vec<u8>) -> Vec<u8>;
        /// Writes and stores THE MANIFEST of a video the page cut itself,
        /// whose init and segments `upload_block` stored at `host` in
        /// this upload: every id in `cut` must be one of those (each
        /// segment's size is what was stored, never what the page says).
        /// The manifest block's id. Then `upload_adopt`.
        fn upload_manifest(host: String, cut: Cut) -> Vec<u8>;
        /// Adopts what `upload_block` stored at `host` since the last
        /// adoption there: exactly ONE of the blocks is a manifest, and
        /// EVERY block it names was stored. One root order, signed with
        /// the account's key in this app, lets `read` (2 anyone signed
        /// in, 3 nobody else yet) read them. Then `publish`.
        fn upload_adopt(host: String, read: u8) -> Stored;
        /// Forgets what `upload_block` stored at `host` and was not adopted.
        fn upload_cancel(host: String);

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
