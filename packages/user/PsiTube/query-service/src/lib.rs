//! `psitube+1`: what is read of PsiTube's records. ONE GraphQL schema,
//! SERVED AS pql AND NOTHING ELSE; anything else is a file of the app's
//! own site, kept in Files (the folder `site`).
//!
//! DEFAULT DENY, BY WHO ASKS. The asker is the signed-in account of the
//! request. WITH NOBODY SIGNED IN NOTHING IS ANSWERED, a public video's
//! record included: an app that answers a request with no user pays for
//! it itself, and PsiTube does not take that bill in v1 (the standing
//! rule: apps other than Home and the store need a sign-in). A request
//! another app's page passed on has no user either (the node hands it on
//! "from nobody"), so it is answered nothing.
//!
//! - A video at level 1 (anyone) or 2 (anyone signed in): to any
//!   signed-in account.
//! - A video at level 3 (listed): TO ITS OWNER ALONE. Who is on the list
//!   is the host's knowledge, not the chain's. How a listed reader learns
//!   of such a video (the owner sends them its manifest id and host) is
//!   not built.
//!
//! This keeps records from apps and from other accounts. IT DOES NOT
//! KEEP THEM FROM WHOEVER RUNS A NODE: they are chain state, titles
//! included.
#![allow(non_snake_case)]

/// The most videos one request is given.
pub const MAX_PAGE: usize = 50;
/// The most rows one request reads to fill a page.
pub const MAX_SCAN: usize = 400;

pub fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

#[psibase::service(name = "psitube+1")]
mod service {
    use crate::{hex, MAX_PAGE, MAX_SCAN};
    use psibase::services::http_server;
    use psibase::*;
    use psitube::tables::*;
    use psitube::LIST;

    const PSITUBE: AccountNumber = psitube::Wrapper::SERVICE;

    /// Everything a page needs to start a video, in one answer.
    #[derive(psio::GraphqlObject, Clone)]
    struct VideoNode {
        /// The id, as a decimal number in text (it may pass 2^53).
        id: String,
        owner: String,
        title: String,
        /// Content ids, 36 bytes in hex; "" where there is none.
        manifest: String,
        thumbnail: String,
        description: String,
        /// The hosts' accounts, the uploader's first.
        hosts: Vec<String>,
        duration_ms: u32,
        width: u32,
        height: u32,
        /// In text (it may pass 2^53).
        bytes: String,
        read: u32,
        /// Seconds since 1970.
        published: u32,
    }

    #[derive(psio::GraphqlObject, Default)]
    struct VideoPage {
        /// The newest first.
        videos: Vec<VideoNode>,
        has_next_page: bool,
        /// What to pass as `before` for the next (older) page.
        end_cursor: String,
    }

    struct Query {
        user: Option<AccountNumber>,
    }

    type Answer<T> = Result<T, String>;

    fn node(video: Video) -> VideoNode {
        VideoNode {
            id: video.id.to_string(),
            owner: video.owner.to_string(),
            title: video.title,
            manifest: hex(&video.manifest),
            thumbnail: hex(&video.thumbnail),
            description: hex(&video.description),
            hosts: video.hosts.iter().map(|host| host.to_string()).collect(),
            duration_ms: video.duration_ms,
            width: video.width as u32,
            height: video.height as u32,
            bytes: video.bytes.to_string(),
            read: video.read as u32,
            published: video.published,
        }
    }

    /// Whether `asker` is answered this record.
    fn may_read(asker: AccountNumber, video: &Video) -> bool {
        video.read != LIST || video.owner == asker
    }

    /// The id a page is read back from: every video below it. None: from the newest.
    fn before_of(before: &Option<String>) -> Answer<u64> {
        match before.as_deref() {
            None | Some("") => Ok(u64::MAX),
            Some(text) => text
                .parse::<u64>()
                .ok()
                .filter(|id| *id > 0 && text.bytes().all(|c| c.is_ascii_digit()))
                .ok_or_else(|| "before is not a page's end".to_string()),
        }
    }

    /// A page from rows given newest first.
    fn page(asker: AccountNumber, rows: impl Iterator<Item = Video>, first: Option<u32>) -> VideoPage {
        let first = (first.unwrap_or(MAX_PAGE as u32) as usize).clamp(1, MAX_PAGE);
        let mut page = VideoPage::default();
        for (read, video) in rows.enumerate() {
            if page.videos.len() == first || read == MAX_SCAN {
                page.has_next_page = true;
                break;
            }
            page.end_cursor = video.id.to_string();
            if may_read(asker, &video) {
                page.videos.push(node(video));
            }
        }
        page
    }

    #[psio::graphql_object]
    impl Query {
        /// One video's record. None: there is none, or it is not the
        /// asker's to read (answered alike), or nobody is signed in.
        fn video(&self, id: String) -> Option<VideoNode> {
            let asker = self.user?;
            let id = id.parse::<u64>().ok().filter(|_| id.bytes().all(|c| c.is_ascii_digit()))?;
            let video = VideoTable::with_service(PSITUBE).get_index_pk().get(&id)?;
            may_read(asker, &video).then(|| node(video))
        }

        /// A channel's videos the asker may read, the newest first, at
        /// most 50 at a time; `before`: the `endCursor` of the page
        /// before. Nobody signed in: none.
        fn channel(&self, owner: String, before: Option<String>, first: Option<u32>) -> Answer<VideoPage> {
            let Some(asker) = self.user else {
                return Ok(VideoPage::default());
            };
            let Ok(owner) = AccountNumber::from_exact(&owner) else {
                return Ok(VideoPage::default());
            };
            let before = before_of(&before)?;
            let table = VideoTable::with_service(PSITUBE);
            Ok(page(asker, table.get_index_by_owner().range((owner, 0)..(owner, before)).rev(), first))
        }

        /// The latest videos of every channel that the asker may read,
        /// the newest first. Nobody signed in: none.
        fn latest(&self, before: Option<String>, first: Option<u32>) -> Answer<VideoPage> {
            let Some(asker) = self.user else {
                return Ok(VideoPage::default());
            };
            let before = before_of(&before)?;
            let table = VideoTable::with_service(PSITUBE);
            Ok(page(asker, table.get_index_pk().range(0..before).rev(), first))
        }
    }

    #[action]
    fn serveSys(request: HttpRequest, _socket: Option<i32>, user: Option<AccountNumber>) -> Option<HttpReply> {
        if get_sender() != http_server::SERVICE {
            abort_message("only the HTTP service may call serveSys");
        }
        // (A request passed on from another app's page arrives with no user.)
        serve_pql(&request, &Query { user }).or_else(|| psibase::serve_site(&request, "site"))
    }
}
