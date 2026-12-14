//! A VIDEO'S MANIFEST (`DESIGN.md`, 1): what is stored for a video beside
//! its blocks, as pssz, and what is made of it.
//!
//! A video is one INIT block, N SEGMENT blocks and this record, each a RAW
//! block of at most [`MAX_BLOCK`] bytes at the host. A block's content id
//! is sha2-256 of exactly the bytes a viewer receives, from the host or
//! from another viewer: THE STORE'S ID IS THE SEGMENT'S CHECK. The
//! manifest's own id is what PsiTube's record on chain keeps; from it
//! everything else is checked.
//!
//! NO PLAYLIST IS STORED. A page is handed the text [`playlist`] makes, in
//! memory: every address in it is a block's name under the page's OWN
//! origin (`/_block/<id>`), which no server answers; the page's own code
//! does (`DESIGN.md`, 3.2). Nothing in the text comes from the manifest
//! but digits and content ids.
//!
//! This crate reads and writes the record with psio and never by hand.

pub use ipfs_core::Cid;

/// The most bytes one block may have and still cross in one envelope to a host.
pub const MAX_BLOCK: u32 = 1_040_000;
/// The longest one segment may play.
pub const MAX_SEGMENT_MS: u32 = 60_000;
/// The most renditions a manifest may list. v1 writes one.
pub const MAX_RENDITIONS: usize = 8;
/// The one version this crate reads.
pub const VERSION: u8 = 1;
/// The one path, under a page's own origin, by which a block is named.
pub const BLOCK_PREFIX: &str = "/_block/";

/// One fMP4 fragment (`moof`+`mdat`) that begins with a key frame.
#[derive(
    Debug, Clone, PartialEq, Eq, psio::PsszPack, psio::PsszUnpack, psio::ToPsszSchema, psio::JsonText,
)]
pub struct Segment {
    /// The block's content id.
    pub cid: [u8; 36],
    pub bytes: u32,
    pub duration_ms: u32,
}

/// One encoding of the video.
#[derive(
    Debug, Clone, PartialEq, Eq, psio::PsszPack, psio::PsszUnpack, psio::ToPsszSchema, psio::JsonText,
)]
pub struct Rendition {
    /// As a player is told: "avc1.4d401e,mp4a.40.2". Letters, digits, `.` and `,` only.
    pub codecs: String,
    pub width: u16,
    pub height: u16,
    /// The peak, in bits a second.
    pub bandwidth: u32,
    /// The init block (`ftyp`+`moov`).
    pub init: [u8; 36],
    pub segments: Vec<Segment>,
}

#[derive(
    Debug, Clone, PartialEq, Eq, psio::PsszPack, psio::PsszUnpack, psio::ToPsszSchema, psio::JsonText,
)]
pub struct VideoManifest {
    pub version: u8,
    pub renditions: Vec<Rendition>,
}

/// The id of a RAW block, from its 36 bytes; None: it is not one (a file's id is not).
pub fn raw_id(cid: &[u8]) -> Option<Cid> {
    Cid::from_bytes(cid).filter(Cid::is_raw)
}

/// Whether `bytes` are the raw block `cid` names: the one check of a
/// block, whoever sent it.
pub fn is_block(cid: &[u8], bytes: &[u8]) -> bool {
    raw_id(cid).is_some_and(|id| id == Cid::of_chunk(bytes))
}

/// Why a manifest is not one a page plays; empty when it is.
pub fn faults(manifest: &VideoManifest) -> Vec<String> {
    let mut out = Vec::new();
    if manifest.version != VERSION {
        out.push(format!("version {} is not {VERSION}", manifest.version));
    }
    if manifest.renditions.is_empty() || manifest.renditions.len() > MAX_RENDITIONS {
        out.push(format!("{} renditions is not 1 to {MAX_RENDITIONS}", manifest.renditions.len()));
    }
    for (r, rendition) in manifest.renditions.iter().enumerate() {
        let codecs = &rendition.codecs;
        if codecs.is_empty()
            || codecs.len() > 64
            || !codecs.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'.' || c == b',')
        {
            out.push(format!("rendition {r}: codecs"));
        }
        if rendition.width == 0 || rendition.height == 0 {
            out.push(format!("rendition {r}: size"));
        }
        if rendition.bandwidth == 0 {
            out.push(format!("rendition {r}: bandwidth"));
        }
        if raw_id(&rendition.init).is_none() {
            out.push(format!("rendition {r}: init is not a raw block's id"));
        }
        if rendition.segments.is_empty() {
            out.push(format!("rendition {r}: no segments"));
        }
        for (i, segment) in rendition.segments.iter().enumerate() {
            if raw_id(&segment.cid).is_none() {
                out.push(format!("rendition {r} segment {i}: not a raw block's id"));
            }
            if segment.bytes == 0 || segment.bytes > MAX_BLOCK {
                out.push(format!("rendition {r} segment {i}: {} bytes is not 1 to {MAX_BLOCK}", segment.bytes));
            }
            if segment.duration_ms == 0 || segment.duration_ms > MAX_SEGMENT_MS {
                out.push(format!("rendition {r} segment {i}: duration"));
            }
            // (Stop at a number: a manifest of 23,000 bad segments says so once.)
            if out.len() >= 16 {
                out.push("…".to_string());
                return out;
            }
        }
    }
    out
}

/// The manifest's block: the record as pssz. Refused where the record is
/// not one a page plays, or would not fit one block.
pub fn pack(manifest: &VideoManifest) -> Result<Vec<u8>, String> {
    let found = faults(manifest);
    if !found.is_empty() {
        return Err(format!("not a manifest: {}", found.join("; ")));
    }
    let bytes = psio::to_pssz(manifest);
    if bytes.len() > MAX_BLOCK as usize {
        return Err(format!("the manifest is {} bytes: more than one block", bytes.len()));
    }
    Ok(bytes)
}

/// The manifest that `bytes`, THE BLOCK `cid` NAMES, hold. Refused where
/// the bytes are not that block, are not the record, or the record is
/// not one a page plays.
pub fn open(cid: &[u8], bytes: &[u8]) -> Result<VideoManifest, String> {
    if !is_block(cid, bytes) {
        return Err("the manifest is not the block its id names".to_string());
    }
    let manifest: VideoManifest = psio::from_pssz(bytes).map_err(|_| "the manifest's block is not a manifest".to_string())?;
    let found = faults(&manifest);
    if !found.is_empty() {
        return Err(format!("not a manifest: {}", found.join("; ")));
    }
    Ok(manifest)
}

/// What a segmenter made, for one rendition: each piece's bytes are named
/// by their own content id, and the peak rate is counted.
pub fn rendition(codecs: &str, width: u16, height: u16, init: &[u8], segments: &[(&[u8], u32)]) -> Rendition {
    let segments: Vec<Segment> = segments
        .iter()
        .map(|(bytes, ms)| Segment {
            cid: Cid::of_chunk(bytes).to_bytes(),
            bytes: bytes.len() as u32,
            duration_ms: *ms,
        })
        .collect();
    Rendition {
        codecs: codecs.to_string(),
        width,
        height,
        bandwidth: peak(&segments),
        init: Cid::of_chunk(init).to_bytes(),
        segments,
    }
}

/// The peak rate of a rendition's segments, bits a second: the most any
/// one of them needs (its bytes over the time it plays).
pub fn peak(segments: &[Segment]) -> u32 {
    segments
        .iter()
        .filter(|segment| segment.duration_ms > 0)
        .map(|segment| (segment.bytes as u64 * 8000).div_ceil(segment.duration_ms as u64))
        .max()
        .unwrap_or(0)
        .min(u32::MAX as u64) as u32
}

/// The ids a rendition names, the init first: what a root order adopts
/// and a permit names, beside the manifest's own block.
pub fn named(rendition: &Rendition) -> Vec<[u8; 36]> {
    std::iter::once(rendition.init)
        .chain(rendition.segments.iter().map(|s| s.cid))
        .collect()
}

/// Whether a CHECKED manifest names `cid` (an init or a segment of any
/// rendition): the only ids a page is ever answered (`DESIGN.md`, 3.2,
/// bound 5).
pub fn names(manifest: &VideoManifest, cid: &[u8]) -> bool {
    manifest
        .renditions
        .iter()
        .any(|r| r.init[..] == *cid || r.segments.iter().any(|s| s.cid[..] == *cid))
}

pub fn duration_ms(rendition: &Rendition) -> u64 {
    rendition.segments.iter().map(|s| s.duration_ms as u64).sum()
}

/// The bytes of a rendition's blocks, the init's not counted (its size is not in the record).
pub fn media_bytes(rendition: &Rendition) -> u64 {
    rendition.segments.iter().map(|s| s.bytes as u64).sum()
}

/// A block's name under `origin`.
pub fn block_address(origin: &str, cid: &Cid) -> String {
    format!("{origin}{BLOCK_PREFIX}{cid}")
}

/// Whether `origin` is an origin and nothing more: a scheme, a host, a
/// port perhaps; no path, no query, nothing a playlist line could be
/// bent with.
pub fn is_origin(origin: &str) -> bool {
    let Some(rest) = origin.strip_prefix("https://").or_else(|| origin.strip_prefix("http://")) else {
        return false;
    };
    let (host, port) = match rest.split_once(':') {
        Some((host, port)) => (host, Some(port)),
        None => (rest, None),
    };
    !host.is_empty()
        && host.len() <= 253
        && host.bytes().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == b'.' || c == b'-')
        && port.map_or(true, |p| !p.is_empty() && p.len() <= 5 && p.bytes().all(|c| c.is_ascii_digit()))
}

/// THE HLS MEDIA PLAYLIST of rendition `index` of a checked manifest, for
/// a page at `origin`.
pub fn playlist(manifest: &VideoManifest, index: usize, origin: &str) -> Result<String, String> {
    let found = faults(manifest);
    if !found.is_empty() {
        return Err(format!("not a manifest: {}", found.join("; ")));
    }
    if !is_origin(origin) {
        return Err("not an origin".to_string());
    }
    let rendition = manifest.renditions.get(index).ok_or("no such rendition")?;
    let id = |cid: &[u8]| raw_id(cid).expect("checked");
    let target = rendition.segments.iter().map(|s| s.duration_ms).max().unwrap_or(0).div_ceil(1000);
    let mut out = format!(
        "#EXTM3U\n#EXT-X-VERSION:7\n#EXT-X-TARGETDURATION:{target}\n#EXT-X-MEDIA-SEQUENCE:0\n#EXT-X-PLAYLIST-TYPE:VOD\n#EXT-X-INDEPENDENT-SEGMENTS\n#EXT-X-MAP:URI=\"{}\"\n",
        block_address(origin, &id(&rendition.init))
    );
    for segment in &rendition.segments {
        out.push_str(&format!(
            "#EXTINF:{}.{:03},\n{}\n",
            segment.duration_ms / 1000,
            segment.duration_ms % 1000,
            block_address(origin, &id(&segment.cid))
        ));
    }
    out.push_str("#EXT-X-ENDLIST\n");
    Ok(out)
}

#[cfg(test)]
mod tests;
