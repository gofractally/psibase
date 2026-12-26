//! Materialize one proven Files site when first requested. No server-supplied
//! path or cursor is used as a URL. A listing is evidence only after we
//! reconstruct the UnixFS links, including compression and Tsize, locally.
//! Normal files stay lazy. Their reader must check the returned bytes against
//! the CID before serving them, as it does for a checkpoint's directory.
use crate::verified_site::Directory;
use psibase::files_format::{self as files, Cid};
use serde::Deserialize;
use std::{collections::HashMap, rc::Rc};

type Check<T> = Result<T, String>;
type Blobs = HashMap<String, Vec<u8>>;
type Reader<'a> = dyn FnMut(&str) -> Check<Vec<u8>> + 'a;

// Bounds apply to the whole expanded app, including repeated subdirectories.
// The transport must also cap a response before buffering it.
const PAGE: usize = 200;
const MAX_PAGES: usize = 2048;
const MAX_LISTINGS: usize = 16 << 20;
const MAX_LINKS: usize = 32_768;
const MAX_CHUNKS: usize = 65_536;

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Listing {
    id: String,
    count: usize,
    entries: Vec<Link>,
    has_next_page: bool,
    end_cursor: String,
}

#[derive(Deserialize)]
struct Link {
    name: String,
    kind: String,
    handle: String,
    encoding: String,
    size: u64,
}

#[derive(Default)]
struct Tree {
    seen: HashMap<Cid, Rc<Vec<Link>>>,
    pages: usize,
    bytes: usize,
    links: usize,
    chunks: usize,
    files: Directory,
    packed: Vec<(String, Cid, u64)>,
    empty: Vec<String>,
}

fn setting(path: &str) -> bool {
    let path = path
        .strip_prefix("/site/")
        .or_else(|| path.strip_prefix('/'))
        .unwrap_or(path);
    matches!(
        path.strip_suffix(files::BR_ENDING).unwrap_or(path),
        "_csp" | "_csp-paths" | "_spa" | "_routes" | "_immutable.txt"
    )
}

impl Tree {
    fn listing(&mut self, cid: Cid, read: &mut Reader<'_>) -> Check<Rc<Vec<Link>>> {
        if let Some(links) = self.seen.get(&cid) {
            return Ok(links.clone());
        }
        let id = cid.to_string();
        let mut links = Vec::<Link>::new();
        let mut count = None;
        loop {
            self.pages += 1;
            if self.pages > MAX_PAGES {
                return Err("Too many site directory pages".into());
            }
            let mut target = format!("/ipfs/{id}?first={PAGE}");
            if let Some(last) = links.last() {
                target.push_str("&after=");
                target.push_str(&files::in_address(&last.name));
            }
            let bytes = read(&target)?;
            if bytes.len() > 1 << 20 || bytes.len() > MAX_LISTINGS - self.bytes {
                return Err("Site directory is too large".into());
            }
            self.bytes += bytes.len();
            let page: Listing =
                serde_json::from_slice(&bytes).map_err(|_| "Invalid site directory listing")?;
            let total = links.len() + page.entries.len();
            if page.id != id
                || page.count > files::MAX_ENTRIES
                || page.count != *count.get_or_insert(page.count)
                || page.entries.len() > PAGE
                || total > page.count
                || page.has_next_page != (total < page.count)
                || (page.entries.is_empty() && page.count != 0)
                || page.end_cursor != page.entries.last().map_or("", |e| e.name.as_str())
            {
                return Err("Inconsistent site directory page".into());
            }
            for link in page.entries {
                if files::name_fault(&link.name).is_some()
                    || links.last().is_some_and(|prev| prev.name >= link.name)
                {
                    return Err("Duplicate, unordered or invalid site link".into());
                }
                links.push(link);
            }
            if !page.has_next_page {
                break;
            }
        }
        let links = Rc::new(links);
        self.seen.insert(cid, links.clone());
        Ok(links)
    }

    // Links in a UnixFS file node have fixed-width contents for every
    // possible chunk hash. Its encoded length depends only on chunk sizes.
    // Use the store's builder and discard the placeholder content ID.
    fn file_size(&mut self, cid: Cid, size: u64) -> Check<u64> {
        let chunk = files::CHUNK as u64;
        if cid.is_raw() != (size <= chunk) {
            return Err("Site file size conflicts with its codec".into());
        }
        if cid.is_raw() {
            return Ok(size);
        }
        let n = size.div_ceil(chunk);
        if n > (MAX_CHUNKS - self.chunks) as u64 {
            return Err("Site exceeds chunk limit".into());
        }
        self.chunks += n as usize;
        let chunks = (0..n)
            .map(|i| ([0; 32], (size - i * chunk).min(chunk) as u32))
            .collect::<Vec<_>>();
        Ok(files::file_link(&chunks).1)
    }

    fn walk(&mut self, cid: Cid, base: &str, depth: usize, read: &mut Reader<'_>) -> Check<u64> {
        let links = self.listing(cid, read)?;
        self.links += links.len();
        if self.links > MAX_LINKS || (depth == files::MAX_DEPTH && !links.is_empty()) {
            return Err("Too many site links or folders nested too deeply".into());
        }
        if links.is_empty() && !base.is_empty() {
            self.empty.push(base.to_owned());
        }
        let mut entries = Vec::with_capacity(links.len());
        for link in links.iter() {
            let child = Cid::parse(&link.handle)
                .filter(|c| c.to_string() == link.handle)
                .ok_or("Invalid site content ID")?;
            let mut path = format!("{base}/{}", link.name);
            let (kind, encoding, tsize) = match (link.kind.as_str(), link.encoding.as_str()) {
                ("folder", "") if !child.is_raw() => {
                    let before = self.files.len();
                    let size = self.walk(child, &path, depth + 1, read)?;
                    // Directory represents a folder by its descendants. Never
                    // turn an unusable policy into an absent one.
                    if size != link.size || (before == self.files.len() && setting(&path)) {
                        return Err("Invalid site folder size or empty policy folder".into());
                    }
                    (files::FOLDER, files::PLAIN, size)
                }
                ("file", "" | "br") => {
                    let tsize = self.file_size(child, link.size)?;
                    let encoding = if link.encoding == "br" {
                        path.push_str(files::BR_ENDING);
                        files::BR
                    } else {
                        files::PLAIN
                    };
                    if self
                        .files
                        .insert(path.clone(), (link.handle.clone(), link.size))
                        .is_some()
                    {
                        return Err("Duplicate site file".into());
                    }
                    self.packed.push((path, child, tsize));
                    (files::FILE, encoding, tsize)
                }
                _ => return Err("Unsupported site folder entry".into()),
            };
            entries.push(files::Entry {
                name: link.name.clone(),
                cid: child,
                tsize,
                kind,
                encoding,
            });
        }
        if let Some(fault) = files::folder_fault(&entries) {
            return Err(fault.into());
        }
        let (actual, size) = files::folder_id(&entries);
        if actual != cid {
            return Err("Site listing differs from its committed folder".into());
        }
        Ok(size)
    }
}

pub fn load(
    root: [u8; 32],
    mut read: impl FnMut(&str) -> Check<Vec<u8>>,
) -> Check<(Directory, Blobs)> {
    load_batched(root, |paths| paths.iter().map(|path| read(path)).collect())
}

pub fn load_batched(
    root: [u8; 32],
    mut get: impl FnMut(&[&str]) -> Check<Vec<Vec<u8>>>,
) -> Check<(Directory, Blobs)> {
    if root == [0; 32] {
        return Err("Missing site commitment".into());
    }
    let mut tree = Tree::default();
    let expected = Cid::node(root);
    tree.walk(expected, "", 0, &mut |path| {
        get(&[path])?
            .pop()
            .ok_or_else(|| "Missing directory page".into())
    })?;
    // Check the flattened paths themselves under exactly the SDK's upload
    // rules. Never fetch a single policy file from an unverified listing.
    let folders = files::build_folders(&tree.packed, &tree.empty)?;
    if folders.last().map(|f| f.cid) != Some(expected) {
        return Err("Site differs from its deployment commitment".into());
    }
    // A UnixFS parent commits a link's CID and Tsize, but the child's
    // kind is in the child. A multi-chunk file and a folder both use
    // DAG-PB. Never let a listing conceal the service directory as a file.
    let has_file = |path: &str| {
        tree.files.contains_key(path)
            || tree
                .files
                .contains_key(&format!("{path}{}", files::BR_ENDING))
    };
    if has_file("/psibase.json") && has_file("/server") {
        return Err("An app's server path must be a directory".into());
    }
    // Independent content-addressed files may be fetched in parallel only
    // after their parent directory has been verified. Keep deterministic order.
    let mut needed = std::collections::BTreeMap::new();
    for (path, (id, size)) in &tree.files {
        // Package policy can restrict automatic updates. Only a bounded,
        // CID-checked plain manifest can advertise a preference.
        let metadata = path == "/psibase.json" && *size <= files::CHUNK as u64;
        if !(setting(path) || metadata || path == "/appstore/img/icon.svg.br") {
            continue;
        }
        if *size > files::CHUNK as u64 {
            return Err("Site policy file is too large".into());
        }
        if needed.insert(id, size).is_some_and(|prev| prev != size) {
            return Err("Conflicting site policy lengths".into());
        }
    }
    let paths = needed
        .keys()
        .map(|id| format!("/ipfs/{id}"))
        .collect::<Vec<_>>();
    let mut policy = Blobs::new();
    if paths.is_empty() {
        return Ok((tree.files, policy));
    }
    let paths = paths.iter().map(String::as_str).collect::<Vec<_>>();
    let data = get(&paths)?;
    if data.len() != paths.len() {
        return Err("Incomplete site policy".into());
    }
    for ((id, size), data) in needed.into_iter().zip(data) {
        if data.len() as u64 != *size || Cid::of_chunk(&data).to_string() != *id {
            return Err("Site policy file differs from its commitment".into());
        }
        policy.insert(id.clone(), data);
    }
    Ok((tree.files, policy))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::{json, Value};

    fn entry(name: &str, cid: Cid, size: u64, kind: &str, encoding: &str) -> Value {
        json!({"name": name, "handle": cid.to_string(), "kind": kind, "size": size, "encoding": encoding})
    }

    fn page(cid: Cid, links: &[Value]) -> Value {
        json!({"id": cid.to_string(), "count": links.len(), "entries": links,
            "endCursor": links.last().map_or("", |e| e["name"].as_str().unwrap()), "hasNextPage": false})
    }

    #[test]
    fn paged_subtree_policy_and_lazy_chunked_file() {
        let policy = b"default-src 'self'";
        let id = Cid::of_chunk(policy);
        let (js, tsize) = files::file_link(&[([6; 32], files::CHUNK as u32), ([7; 32], 5)]);
        let size = files::CHUNK as u64 + 5;
        let folders = files::build_folders(
            &[
                ("/site/_csp".into(), id, policy.len() as u64),
                ("/site/a.js.br".into(), js, tsize),
            ],
            &["/empty #&".to_owned()],
        )
        .unwrap();
        let empty = &folders[0];
        let site = &folders[1];
        let root = folders[2].cid;
        let mut first = page(
            root,
            &[entry("empty #&", empty.cid, empty.tsize, "folder", "")],
        );
        first["count"] = json!(2);
        first["hasNextPage"] = json!(true);
        let mut last = page(root, &[entry("site", site.cid, site.tsize, "folder", "")]);
        last["count"] = json!(2);
        let inner = page(
            site.cid,
            &[
                entry("_csp", id, policy.len() as u64, "file", ""),
                entry("a.js", js, size, "file", "br"),
            ],
        );
        let mut replies = HashMap::from([
            (
                format!("/ipfs/{root}?first=200"),
                first.to_string().into_bytes(),
            ),
            (
                format!("/ipfs/{root}?first=200&after=empty%20%23%26"),
                last.to_string().into_bytes(),
            ),
            (
                format!("/ipfs/{}?first=200", empty.cid),
                page(empty.cid, &[]).to_string().into_bytes(),
            ),
            (
                format!("/ipfs/{}?first=200", site.cid),
                inner.to_string().into_bytes(),
            ),
            (format!("/ipfs/{id}"), policy.to_vec()),
        ]);
        let (directory, bytes) =
            load(root.digest, |path| Ok(replies.remove(path).unwrap())).unwrap();
        assert!(replies.is_empty());
        assert_eq!(directory.len(), 2);
        assert_eq!(directory["/site/a.js.br"], (js.to_string(), size));
        assert_eq!(bytes.len(), 1);
        assert_eq!(bytes[&id.to_string()], policy);
    }

    #[test]
    fn rejects_forged_names_sizes_encoding_cursors_and_policy_bytes() {
        let id = Cid::of_chunk(b"closed");
        let root = files::build_folders(&[("/_csp".into(), id, 6)], &[]).unwrap()[0].cid;
        let link = entry("_csp", id, 6, "file", "");
        let good = page(root, std::slice::from_ref(&link));
        for change in [
            json!({"count": 2}),
            json!({"count": 2, "hasNextPage": true, "endCursor": "../other"}),
            json!({"id":id.to_string()}),
            json!({"entries":[], "count":1, "hasNextPage":true, "endCursor": ""}),
            json!({"entries":[link.clone(),link.clone()], "count":2}),
            json!({"entries":[entry("/_csp",id,6,"file","")], "endCursor": "/_csp"}),
            json!({"entries":[entry("_csp",id,6,"file","br")]}),
            json!({"entries":[entry("_csp",id,5,"file","")]}),
            json!({"entries":[entry("_csp",Cid::node([0;32]),u64::MAX,"file","")]}),
        ] {
            let mut bad = good.clone();
            bad.as_object_mut()
                .unwrap()
                .extend(change.as_object().unwrap().clone());
            let mut calls = 0;
            assert!(load(root.digest, |_| {
                calls += 1;
                Ok(bad.to_string().into_bytes())
            })
            .is_err());
            assert_eq!(calls, 1, "{change}");
        }
        assert!(
            load(root.digest, |path| Ok(if path == format!("/ipfs/{id}") {
                b"forged".to_vec()
            } else {
                good.to_string().into_bytes()
            }))
            .is_err()
        );
    }

    #[test]
    fn app_cannot_relabel_its_service_directory_as_a_file() {
        let manifest = Cid::of_chunk(b"{}");
        let (id, tsize) = files::file_link(&[([2; 32], files::CHUNK as u32), ([3; 32], 1)]);
        for ending in ["", ".br"] {
            let encoding = if ending.is_empty() { "" } else { "br" };
            let root = files::build_folders(
                &[
                    (format!("/psibase.json{ending}"), manifest, 2),
                    ("/server".into(), id, tsize),
                ],
                &[],
            )
            .unwrap()[0]
                .cid;
            let listing = page(
                root,
                &[
                    entry("psibase.json", manifest, 2, "file", encoding),
                    entry("server", id, files::CHUNK as u64 + 1, "file", ""),
                ],
            );
            assert_eq!(
                load(root.digest, |_| Ok(listing.to_string().into_bytes())).unwrap_err(),
                "An app's server path must be a directory"
            );
        }
    }

    #[test]
    fn file_link_lengths_match_real_hashes_across_fanout() {
        for n in [1, 2, files::MAX_LINKS, files::MAX_LINKS + 1] {
            let chunks = vec![([17; 32], files::CHUNK as u32); n];
            let (id, tsize) = files::file_link(&chunks);
            assert_eq!(
                Tree::default()
                    .file_size(id, (n * files::CHUNK) as u64)
                    .unwrap(),
                tsize
            );
        }
    }
}
