use crate::files_format::Cid;
use crate::PackageHandle;

/// THE HANDLE OF A FILE IN THE CONTENT STORE (the Files app, `ipfs`), as
/// a query answers it: a token's icon is one. It is the content id the
/// store gives the file's bytes ([`Cid`], `packages/user/Ipfs/FORMAT.md`).
///
/// In every binary format it is its 36 bytes ([`PackageHandle`]: the
/// version, the codec, the hash's code and length, the 32 bytes of the
/// hash), and nothing else. In JSON and in GraphQL it is the content id's
/// text: 59 characters, `b` and then base32 in lower case. Text that is
/// no content id is no value.
///
/// The file is at `https://ipfs.<network>/ipfs/<text>`, the content
/// store's own door by id (`packages/user/Ipfs/FORMAT.md`, "Fetched by
/// id"); a page asks for it through its own host, `/proxy/ipfs/ipfs/<text>`.
#[derive(
    Debug,
    PartialEq,
    Eq,
    Copy,
    Clone,
    Hash,
    psio::PsszPack,
    psio::PsszUnpack,
    psio::PsszView,
    psio::ToPsszSchema,
    psio::Serde,
)]
#[psio(definition_will_not_change, custom = "ContentId")]
pub struct ContentId {
    /// The 36 bytes of the content id, as the token service keeps them.
    pub bytes: PackageHandle,
}

impl ContentId {
    /// The content id these 36 bytes are; their form is not checked
    /// here (`cid` says whether they are one).
    pub const fn new(bytes: PackageHandle) -> Self {
        ContentId { bytes }
    }

    /// The content id these bytes are. `None`: they are none (a record
    /// the token service wrote never holds such: it refuses them).
    pub fn cid(&self) -> Option<Cid> {
        Cid::from_bytes(&self.bytes)
    }
}

impl From<Cid> for ContentId {
    fn from(cid: Cid) -> Self {
        ContentId {
            bytes: cid.to_bytes(),
        }
    }
}

/// The text of a content id is the value, read strictly. (Bytes that are
/// no content id are written in hex, which does not read back.)
impl psio::json::TextForm for ContentId {
    fn to_text(&self, out: &mut String) {
        out.push_str(&crate::package_handle_text(&self.bytes));
    }
    fn from_text(text: &str) -> Option<Self> {
        Cid::parse(text).map(ContentId::from)
    }
}
psio::json_text_form!(ContentId);
// One scalar for both doors: its text for a query sent as text, its 36
// bytes for a query sent as pql.
psio::async_graphql_scalar!(ContentId, "ContentId", pql);

impl std::fmt::Display for ContentId {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&crate::package_handle_text(&self.bytes))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_content_id_is_its_text_in_json_and_its_36_bytes_in_pssz() {
        let cid = Cid::of_chunk(b"an icon");
        let id = ContentId::from(cid);
        let text = cid.to_string();
        assert_eq!(text.len(), 59);
        assert_eq!(psio::to_json(&id), format!("\"{text}\""));
        assert_eq!(
            psio::from_json::<ContentId>(&format!("\"{text}\"")).unwrap(),
            id
        );
        assert_eq!(id.to_string(), text);
        // The 36 bytes, and nothing else.
        assert_eq!(psio::to_pssz(&id), cid.to_bytes());
        assert_eq!(psio::from_pssz::<ContentId>(&cid.to_bytes()).unwrap(), id);
        assert_eq!(id.cid(), Some(cid));
        // Text that is no content id is no value: hex, a short text, a
        // capital, the empty text.
        let hex = format!("\"{}\"", psio::to_hex(&cid.to_bytes()).to_lowercase());
        let upper = format!("\"{}\"", text.to_uppercase());
        for bad in [hex.as_str(), "\"bafk\"", upper.as_str(), "\"\""] {
            assert!(psio::from_json::<ContentId>(bad).is_err(), "{bad}");
        }
        // Bytes that are none have no content id.
        assert_eq!(ContentId::new([0; 36]).cid(), None);
    }
}
