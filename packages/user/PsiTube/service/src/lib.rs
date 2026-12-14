//! PSITUBE'S RECORDS (`../DESIGN.md`, 2): for each video, what a page
//! needs to find and start it, and nothing of the video itself.
//!
//! THE VIDEO IS NOT HERE. Its blocks (an init block, segments, and the
//! manifest that names them) are kept at a host, in the owner's own
//! storage in this app; a record says the manifest's content id and
//! which hosts keep it. From that one id a page checks everything else
//! it is given, by the host or by another viewer. A thumbnail is a
//! block at the host too: no picture is chain state.
//!
//! TWO TABLES. `Video`: one row a video. `Next`: the one counter ids
//! come from.
//!
//! EVERY ACTION IS TAKEN ONLY FROM THE ACCOUNT IT IS ABOUT: a video is
//! an account's because that account sent the transaction, and only it
//! changes or removes the row.
//!
//! WHAT IS NOT CHECKED, ON PURPOSE: that the hosts named are registered
//! hosts, that they keep the blocks, that the manifest is a manifest,
//! and that `read` is the level the owner set at the host. A wrong word
//! here harms only the owner's own video: a viewer's page verifies the
//! host against the registry before it reaches it, checks every block
//! against its id, and is answered by the host as the host's own row
//! says, whatever this one says.
//!
//! NO EVENTS YET (subscriptions and notices are not built).
//!
//! READS are the query service's (`psitube+1`), default deny.

#![allow(non_snake_case)]

/// The most bytes of a title.
pub const MAX_TITLE: usize = 200;
/// The most hosts a record names.
pub const MAX_HOSTS: usize = 4;
/// The longest video a record is taken for: four hours (the service's
/// own setting; `../DESIGN.md`, 7.2).
pub const MAX_DURATION_MS: u32 = 4 * 60 * 60 * 1000;
/// The read levels, as a host keeps them.
pub const PUBLIC: u8 = 1;
pub const SIGNED_IN: u8 = 2;
pub const LIST: u8 = 3;

/// Whether 36 bytes are the content id of a RAW block (version 1, raw, sha2-256).
pub fn raw_id(cid: &[u8]) -> bool {
    cid.len() == 36 && cid[..4] == [1, 0x55, 0x12, 0x20]
}

#[psibase::service_tables]
pub mod tables {
    use psibase::AccountNumber;

    #[table(name = "VideoTable", index = 0)]
    #[derive(
        Debug,
        Clone,
        PartialEq,
        Eq,
        psio::PsszPack,
        psio::PsszUnpack,
        psio::PsszView,
        psio::ToPsszSchema,
        psio::JsonText,
    )]
    pub struct Video {
        #[primary_key]
        pub id: u64,
        pub owner: AccountNumber,
        pub title: String,
        /// The content id of the manifest block (a raw block).
        pub manifest: [u8; 36],
        /// The thumbnail's block at the host: 36 bytes, or empty for none.
        pub thumbnail: Vec<u8>,
        /// A description's block at the host (Markdown): 36 bytes, or empty.
        pub description: Vec<u8>,
        /// The accounts of the hosts that keep the blocks, the
        /// uploader's first. As the owner said it: not checked.
        pub hosts: Vec<AccountNumber>,
        pub duration_ms: u32,
        pub width: u16,
        pub height: u16,
        /// The bytes of the video's blocks.
        pub bytes: u64,
        /// 1 anyone, 2 anyone signed in, 3 those the owner listed at
        /// the host. A STATEMENT FOR THE PAGE (what to say before
        /// playing, who will pay): the host's own row decides.
        pub read: u8,
        /// The time of the block that published it, in seconds since 1970.
        pub published: u32,
    }

    impl Video {
        /// A channel's videos in one range, in the order published.
        #[secondary_key(1)]
        pub fn by_owner(&self) -> (AccountNumber, u64) {
            (self.owner, self.id)
        }
    }

    /// The one counter: the id the next video gets.
    #[table(name = "NextTable", index = 1)]
    #[derive(
        Debug,
        Clone,
        Default,
        PartialEq,
        Eq,
        psio::PsszPack,
        psio::PsszUnpack,
        psio::PsszView,
        psio::ToPsszSchema,
        psio::JsonText,
    )]
    pub struct Next {
        pub id: u64,
    }

    impl Next {
        #[primary_key]
        pub fn pk(&self) {}
    }
}

/// What a video is published with.
#[derive(
    Debug,
    Clone,
    PartialEq,
    Eq,
    psio::PsszPack,
    psio::PsszUnpack,
    psio::PsszView,
    psio::ToPsszSchema,
    psio::JsonText,
)]
pub struct Publish {
    pub title: String,
    pub manifest: [u8; 36],
    pub thumbnail: Vec<u8>,
    pub description: Vec<u8>,
    pub hosts: Vec<psibase::AccountNumber>,
    pub duration_ms: u32,
    pub width: u16,
    pub height: u16,
    pub bytes: u64,
    pub read: u8,
}

/// Why a title is not one; None when it is.
pub fn title_fault(title: &str) -> Option<&'static str> {
    if title.trim().is_empty() {
        Some("a video has a title")
    } else if title.len() > MAX_TITLE {
        Some("a title is at most 200 bytes")
    } else if title.chars().any(char::is_control) {
        Some("a title is one line of text")
    } else {
        None
    }
}

/// Why a level is not one; None when it is.
pub fn read_fault(read: u8) -> Option<&'static str> {
    (!(PUBLIC..=LIST).contains(&read)).then_some("read is 1 (anyone), 2 (anyone signed in) or 3 (listed)")
}

/// Why an optional block id is not one; None when it is empty or a raw block's.
pub fn block_fault(cid: &[u8], what: &'static str) -> Option<&'static str> {
    (!cid.is_empty() && !raw_id(cid)).then_some(what)
}

#[psibase::service(name = "psitube", tables = "tables")]
pub mod service {
    use crate::tables::*;
    use crate::{block_fault, raw_id, read_fault, title_fault, Publish, MAX_DURATION_MS, MAX_HOSTS};
    use psibase::services::transact::Wrapper as Transact;
    use psibase::*;

    fn check(condition: bool, message: &str) {
        if !condition {
            abort_message(message);
        }
    }

    fn refuse(fault: Option<&'static str>) {
        if let Some(message) = fault {
            abort_message(message);
        }
    }

    /// The time of the block being made, in seconds.
    fn now() -> u32 {
        let act = Transact::pack_from(get_service()).currentBlock();
        let header = call_or_abort(act.sender, act.service, act.method, &act.rawData, 0);
        use psibase::BlockHeaderPsszAccessors;
        let time = psio::PsszView::<BlockHeader>::trusted(&header).time();
        (i64::from_le_bytes(time.bytes()[..8].try_into().unwrap()) / 1_000_000) as u32
    }

    /// The sender's video `id`, or the transaction ends.
    fn own(id: u64) -> Video {
        let video = VideoTable::read().get_index_pk().get(&id);
        check(video.is_some(), "no such video");
        let video = video.unwrap();
        check(video.owner == get_sender(), "only its owner changes a video");
        video
    }

    /// The sender publishes a video whose blocks it has stored at
    /// `hosts` and whose read level it has set there. Answers the
    /// video's id. THE ONE TRANSACTION A PERSON SIGNS TO PUBLISH.
    #[action]
    fn publish(video: Publish) -> u64 {
        refuse(title_fault(&video.title));
        check(raw_id(&video.manifest), "the manifest is a raw block's content id");
        refuse(block_fault(&video.thumbnail, "the thumbnail is a raw block's content id, or empty"));
        refuse(block_fault(&video.description, "the description is a raw block's content id, or empty"));
        check(
            !video.hosts.is_empty() && video.hosts.len() <= MAX_HOSTS,
            "a video is kept at one to four hosts",
        );
        check(
            video.hosts.iter().all(|host| host.value != 0)
                && video.hosts.iter().enumerate().all(|(i, host)| !video.hosts[..i].contains(host)),
            "each host is an account, named once",
        );
        check(
            video.duration_ms > 0 && video.duration_ms <= MAX_DURATION_MS,
            "a video plays for up to four hours",
        );
        check(video.width > 0 && video.height > 0, "a video has a size");
        check(video.bytes > 0, "a video has bytes");
        refuse(read_fault(video.read));

        let counter = NextTable::new();
        let id = counter.get_index_pk().get(&()).map_or(1, |next| next.id);
        counter.put(&Next { id: id + 1 }).unwrap();
        VideoTable::new()
            .put(&Video {
                id,
                owner: get_sender(),
                title: video.title,
                manifest: video.manifest,
                thumbnail: video.thumbnail,
                description: video.description,
                hosts: video.hosts,
                duration_ms: video.duration_ms,
                width: video.width,
                height: video.height,
                bytes: video.bytes,
                read: video.read,
                published: now(),
            })
            .unwrap();
        id
    }

    /// The owner changes what is said OF a video: its title, thumbnail,
    /// description, and the read level it has set at the host. The
    /// video itself (its manifest, size and length) is not changed: a
    /// new encoding is a new video.
    #[action]
    fn edit(id: u64, title: String, thumbnail: Vec<u8>, description: Vec<u8>, read: u8) {
        let mut video = own(id);
        refuse(title_fault(&title));
        refuse(block_fault(&thumbnail, "the thumbnail is a raw block's content id, or empty"));
        refuse(block_fault(&description, "the description is a raw block's content id, or empty"));
        refuse(read_fault(read));
        video.title = title;
        video.thumbnail = thumbnail;
        video.description = description;
        video.read = read;
        VideoTable::new().put(&video).unwrap();
    }

    /// The owner removes the record. THE BLOCKS ARE NOT TOUCHED: they
    /// are the owner's at its host, released by its own root order.
    #[action]
    fn remove(id: u64) {
        own(id);
        VideoTable::new().erase(&id);
    }
}

#[cfg(all(test, target_family = "wasm"))]
mod tests;
