//! An app's site, kept in the Files app (the `ipfs` service) as the folder
//! `site` of the app account's files (gofractally/psibase#2443), and
//! published as the folder the account's code entry names
//! (gofractally/psibase#3374).
//!
//! A package whose service says `site-store = "files"` carries its pages
//! under `site/<account>/` in its archive. Installing it:
//!
//! 1. the chunks, file trees and folders of the whole site are computed
//!    here, exactly as the Files uploader computes them (`ipfs-core`:
//!    1,048,576-byte chunks, CIDv1, raw leaves, the folder format), so the
//!    site's id is known before a byte is sent;
//! 2. the chain is asked which of them it has (`have`), and only the rest
//!    is uploaded. What is uploaded is inert: nothing names it yet;
//!    A file the package carries as `<name>.br` was compressed where the
//!    package was built (Brotli, quality 11: `ipfs-core`'s `compress`,
//!    gofractally/psibase#2430): those bytes are stored as they are, under
//!    the name without `.br`, and served with `Content-Encoding: br`.
//!    Nothing is compressed here, so the ids of a package's site are the
//!    same wherever and however often it is installed;
//! 3. THE SWITCH makes it the site: three actions from the app's account,
//!    in one transaction ([`SitePlan::switch_actions`]). `ipfs.setPath(
//!    "/site", <the site's id>)` keeps the folder in the account's files;
//!    `setcode.setEntry(account, SITE_KIND, <the digest of that id>)`
//!    names it in the account's code entries, which the node keeps and
//!    commits to in every block header; `ipfs.followEntry(account)` makes
//!    the file store hold the folder the entry names. The store serves an
//!    account's pages only while what it holds is what the entry names, so
//!    none of the three publishes alone. They are in the same transaction
//!    as the package's `setCode` and postinstall actions, so the pages and
//!    the code they talk to change in one block or not at all.

use crate::files_format::{
    self as ipfs_core, Cid, Digest, FolderSpec, NodeSpec, CHUNK, MAX_CHUNKS_PER_ACTION,
};
use crate::services::ipfs::{self, ChunkIn, EntryIn};
use crate::services::setcode;
use crate::{AccountNumber, Action, ServiceWrapper, SITE_KIND};
use std::collections::{HashMap, HashSet};

/// The folder of an app account's files that is its site.
pub const SITE_PATH: &str = "/site";

/// Where the bytes of an installed site are kept: the replicated tier
/// (every node has them and serves them; no transaction reads them). The
/// same for pages, scripts, styles and the client plugin's modules. This
/// constant is the one place that says so.
pub const SITE_TIER: u8 = ipfs_core::REPLICATED;

/// The most content ids one `have` query takes (`r-ipfs`: `MAX_HAVE`).
#[cfg(not(target_family = "wasm"))]
pub const MAX_HAVE: usize = 1024;

/// A site, as it will be stored: everything it is made of, and its id.
#[derive(Debug, Clone)]
pub struct SitePlan {
    /// The app account whose `site` folder this is.
    pub account: AccountNumber,
    /// The site folder's content id: the hash of everything in it.
    pub id: Cid,
    /// Every chunk of every file, once.
    chunks: Vec<(Digest, Vec<u8>)>,
    /// The nodes of the files of more than one chunk, children first, once.
    nodes: Vec<NodeSpec>,
    /// The folders, each after the folders it names; the last is the site.
    folders: Vec<FolderSpec>,
    /// The number of files, and their bytes AS STORED (of a file carried
    /// compressed: the compressed bytes).
    pub files: usize,
    pub bytes: u64,
    /// How many of the files are stored compressed.
    pub compressed: usize,
    /// The chunks that must be in the objective tier (a transaction reads
    /// them: service code). The rest go to `SITE_TIER`.
    objective: HashSet<Digest>,
    /// Every file: its path and its content id.
    pub file_ids: Vec<(String, Cid)>,
}

/// What an upload sends, and what it leaves out because the chain has it.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct UploadSize {
    pub chunks: usize,
    pub chunk_bytes: u64,
    pub chunks_sent: usize,
    pub chunk_bytes_sent: u64,
    pub nodes_sent: usize,
    pub folders_sent: usize,
}

impl SitePlan {
    /// The site of `files`: (path within the site, bytes). A path is
    /// `/index.html`, `/assets/app.js`; `/assets/app.js.br` is the file
    /// `/assets/app.js` whose bytes here are its Brotli stream.
    pub fn new(
        account: AccountNumber,
        files: Vec<(String, Vec<u8>)>,
    ) -> Result<SitePlan, anyhow::Error> {
        SitePlan::with_tiers(account, files, |_| false)
    }

    /// As `new`, for any folder of an account's files: the files whose
    /// path `objective` says yes to are stored where a transaction can
    /// read them (an app folder's code files, gofractally/psibase#2482).
    pub fn with_tiers(
        account: AccountNumber,
        files: Vec<(String, Vec<u8>)>,
        objective: impl Fn(&str) -> bool,
    ) -> Result<SitePlan, anyhow::Error> {
        let compressed = files
            .iter()
            .filter(|(path, _)| path.ends_with(ipfs_core::BR_ENDING))
            .count();
        let mut seen_chunks = HashSet::new();
        let mut seen_nodes = HashSet::new();
        let mut chunks = Vec::new();
        let mut nodes = Vec::new();
        let mut links = Vec::new();
        let mut needed = HashSet::new();
        let mut bytes = 0u64;
        let count = files.len();
        for (path, data) in files {
            bytes += data.len() as u64;
            let parts: Vec<&[u8]> = if data.is_empty() {
                vec![&data[..]]
            } else {
                data.chunks(CHUNK).collect()
            };
            let list: Vec<(Digest, u32)> = parts
                .iter()
                .map(|part| (ipfs_core::sha256(part), part.len() as u32))
                .collect();
            let (root, tree) = ipfs_core::build_tree(&list);
            let tsize = tree.last().map_or(list[0].1 as u64, |node| node.tsize);
            let readable = objective(&path);
            for ((digest, _), part) in list.iter().zip(&parts) {
                if readable {
                    needed.insert(*digest);
                }
                if seen_chunks.insert(*digest) {
                    chunks.push((*digest, part.to_vec()));
                }
            }
            for node in tree {
                if seen_nodes.insert(node.digest) {
                    nodes.push(node);
                }
            }
            links.push((path, root, tsize));
        }
        let folders = ipfs_core::build_folders(&links, &[]).map_err(|fault| {
            anyhow::anyhow!("the site of {account} cannot be stored in Files: {fault}")
        })?;
        let id = folders.last().expect("a tree has a top folder").cid;
        let file_ids = links
            .iter()
            .map(|(path, cid, _)| (path.clone(), *cid))
            .collect();
        Ok(SitePlan {
            account,
            id,
            chunks,
            nodes,
            folders,
            files: count,
            bytes,
            compressed,
            objective: needed,
            file_ids,
        })
    }

    /// Every content id the site is made of: what the chain is asked about.
    pub fn handles(&self) -> Vec<Cid> {
        let mut out: Vec<Cid> = self
            .chunks
            .iter()
            .map(|(digest, _)| Cid::raw(*digest))
            .collect();
        out.extend(self.nodes.iter().map(|node| Cid::node(node.digest)));
        out.extend(self.folders.iter().map(|folder| folder.cid));
        out
    }

    /// The actions that store the chunks the chain does not have (`have`:
    /// what it has), sent by `uploader`. Each holds at most two chunks.
    /// They depend on nothing and on no order: they may be sent in any
    /// number of transactions at once.
    pub fn chunk_actions(&self, uploader: AccountNumber, have: &HashSet<Cid>) -> Vec<Action> {
        let mut out = Vec::new();
        for tier in [ipfs_core::OBJECTIVE, SITE_TIER] {
            let missing: Vec<&(Digest, Vec<u8>)> = self
                .chunks
                .iter()
                .filter(|(digest, _)| {
                    !have.contains(&Cid::raw(*digest))
                        && (self.objective.contains(digest) == (tier == ipfs_core::OBJECTIVE))
                })
                .collect();
            out.extend(missing.chunks(MAX_CHUNKS_PER_ACTION).map(|group| {
                let chunks = group
                    .iter()
                    .map(|(digest, data)| ChunkIn {
                        hash: (*digest).into(),
                        data: data.clone(),
                    })
                    .collect();
                ipfs::Wrapper::pack_from(uploader).putChunks(chunks, tier)
            }));
        }
        out
    }

    /// What the chain has of this plan WHERE THE PLAN NEEDS IT, from the
    /// tier it says each content id is in (`files_tiers`: 0 objective, 1
    /// replicated, -1 not stored): a chunk that must be objective and is
    /// only replicated is not had, and is put again as objective.
    pub fn stored_in_tier(&self, tiers: &HashMap<Cid, i32>) -> HashSet<Cid> {
        self.handles()
            .into_iter()
            .filter(|cid| match tiers.get(cid) {
                Some(0) => true,
                Some(1) => !(cid.is_raw() && self.objective.contains(&cid.digest)),
                _ => false,
            })
            .collect()
    }

    /// The actions that make the file trees and folders the chain does
    /// not have, sent by `uploader`, IN ORDER: each names only what is
    /// stored by the chunk actions and the actions before it.
    pub fn structure_actions(&self, uploader: AccountNumber, have: &HashSet<Cid>) -> Vec<Action> {
        let mut out = Vec::new();
        for node in &self.nodes {
            if !have.contains(&Cid::node(node.digest)) {
                out.push(ipfs::Wrapper::pack_from(uploader).mkNode(
                    node.digest.into(),
                    node.depth,
                    node.children.iter().map(|child| (*child).into()).collect(),
                ));
            }
        }
        for folder in &self.folders {
            if !have.contains(&folder.cid) {
                // (By the name of the IPFS form: a compressed file's ends in `.br`.)
                let entries = folder
                    .entries
                    .iter()
                    .map(|entry| EntryIn {
                        name: entry.link_name().into_owned(),
                        id: entry.cid.to_string(),
                    })
                    .collect();
                out.push(ipfs::Wrapper::pack_from(uploader).putFolder(entries));
            }
        }
        out
    }

    /// THE SWITCH: this folder becomes the app's site. ONE GROUP, which a
    /// transaction must not split: a reader of any block sees the site as
    /// it was or as it is.
    ///
    /// - `ipfs.setPath("/site", id)`: the folder is kept in the app's
    ///   files. Where the uploader is another account than the app, it
    ///   then lets go of the folder it uploaded (`unhold`), which the
    ///   app's files now hold.
    /// - `setcode.setEntry(account, SITE_KIND, digest of id)`, the app's
    ///   own action: the account's code entry names the folder.
    /// - `ipfs.followEntry(account)`, LAST: the file store holds the
    ///   folder the entry names, and from here on serves it.
    ///
    /// Sent apart they publish nothing: the store serves an account's
    /// pages only while what it holds as published is what the entry
    /// names.
    pub fn switch_actions(&self, uploader: AccountNumber) -> Vec<Action> {
        let mut out = vec![ipfs::Wrapper::pack_from(self.account)
            .setPath(SITE_PATH.to_string(), self.id.to_string())];
        if uploader != self.account {
            out.push(ipfs::Wrapper::pack_from(uploader).unhold(vec![self.id.to_string()]));
        }
        out.extend(publish_actions(self.account, &self.id));
        out
    }

    pub fn upload_size(&self, have: &HashSet<Cid>) -> UploadSize {
        let mut size = UploadSize::default();
        for (digest, data) in &self.chunks {
            size.chunks += 1;
            size.chunk_bytes += data.len() as u64;
            if !have.contains(&Cid::raw(*digest)) {
                size.chunks_sent += 1;
                size.chunk_bytes_sent += data.len() as u64;
            }
        }
        size.nodes_sent = self
            .nodes
            .iter()
            .filter(|node| !have.contains(&Cid::node(node.digest)))
            .count();
        size.folders_sent = self
            .folders
            .iter()
            .filter(|folder| !have.contains(&folder.cid))
            .count();
        size
    }
}

/// What PUBLISHES the folder `id` as `account`'s pages, once the file store
/// has it whole (a path of the account's files names it, or anything else
/// holds it): the account's own `setcode.setEntry` with the digest of the
/// folder's id, and `ipfs.followEntry`, in this order and in one
/// transaction. Every road that publishes ends with these two.
pub fn publish_actions(account: AccountNumber, id: &Cid) -> [Action; 2] {
    [
        setcode::Wrapper::pack_from(account).setEntry(account, SITE_KIND, id.digest.into()),
        ipfs::Wrapper::pack_from(account).followEntry(account),
    ]
}

/// What takes an app's site down and out of its files (a package that kept
/// its site in Files is removed, or no longer has one). ONE GROUP, which a
/// transaction must not split: the account's code entry of its pages is
/// removed (`setcode.setEntry` with the hash of zeros), the folder is
/// taken out of its files (`ipfs.unpin`), and the file store lets go of
/// what it held as published (`ipfs.followEntry`, last).
pub fn remove_site_actions(account: AccountNumber) -> Vec<Action> {
    vec![
        setcode::Wrapper::pack_from(account).setEntry(account, SITE_KIND, [0u8; 32].into()),
        ipfs::Wrapper::pack_from(account).unpin(SITE_PATH.to_string()),
        ipfs::Wrapper::pack_from(account).followEntry(account),
    ]
}

/// Which of `handles` the chain's file store has.
#[cfg(not(target_family = "wasm"))]
pub async fn files_stored(
    base_url: &reqwest::Url,
    client: &mut reqwest::Client,
    handles: &[Cid],
) -> Result<HashSet<Cid>, anyhow::Error> {
    #[derive(serde::Deserialize)]
    struct Have {
        have: Vec<bool>,
    }
    let mut out = HashSet::new();
    for group in handles.chunks(MAX_HAVE) {
        let list: Vec<String> = group.iter().map(|cid| format!("\"{cid}\"")).collect();
        let answer: Have = crate::gql_query(
            base_url,
            client,
            ipfs::SERVICE,
            format!("query {{ have(handles: [{}]) }}", list.join(",")),
        )
        .await?;
        if answer.have.len() != group.len() {
            return Err(anyhow::anyhow!(
                "the file store answered for {} of {} content ids",
                answer.have.len(),
                group.len()
            ));
        }
        out.extend(
            group
                .iter()
                .zip(answer.have)
                .filter(|(_, stored)| *stored)
                .map(|(cid, _)| *cid),
        );
    }
    Ok(out)
}

/// Where the chain's file store has each of `handles`: 0 objective (a
/// node or a folder always is), 1 replicated, -1 not stored.
#[cfg(not(target_family = "wasm"))]
pub async fn files_tiers(
    base_url: &reqwest::Url,
    client: &mut reqwest::Client,
    handles: &[Cid],
) -> Result<HashMap<Cid, i32>, anyhow::Error> {
    #[derive(serde::Deserialize)]
    struct Tiers {
        tiers: Vec<i32>,
    }
    let mut out = HashMap::new();
    for group in handles.chunks(MAX_HAVE) {
        let list: Vec<String> = group.iter().map(|cid| format!("\"{cid}\"")).collect();
        let answer: Tiers = crate::gql_query(
            base_url,
            client,
            ipfs::SERVICE,
            format!("query {{ tiers(handles: [{}]) }}", list.join(",")),
        )
        .await?;
        if answer.tiers.len() != group.len() {
            return Err(anyhow::anyhow!(
                "the file store answered for {} of {} content ids",
                answer.tiers.len(),
                group.len()
            ));
        }
        out.extend(group.iter().copied().zip(answer.tiers));
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate as psibase;
    use crate::account;

    fn site(files: &[(&str, &[u8])]) -> SitePlan {
        SitePlan::new(
            account!("app"),
            files
                .iter()
                .map(|(path, data)| (path.to_string(), data.to_vec()))
                .collect(),
        )
        .unwrap()
    }

    fn method(name: &str) -> crate::MethodNumber {
        crate::MethodNumber::from(name)
    }

    fn pattern(size: usize, seed: u8) -> Vec<u8> {
        (0..size)
            .map(|i| ((i as u32).wrapping_mul(2654435761) >> 24) as u8 ^ seed)
            .collect()
    }

    /// What a chain that took these actions has.
    fn after(plan: &SitePlan, have: &HashSet<Cid>) -> HashSet<Cid> {
        let mut have = have.clone();
        have.extend(plan.handles());
        have
    }

    fn chunk_hashes(actions: &[Action]) -> Vec<Digest> {
        actions
            .iter()
            .flat_map(|action| {
                assert_eq!(
                    (action.service, action.method),
                    (ipfs::SERVICE, method("putChunks"))
                );
                let (chunks, tier): (Vec<ChunkIn>, u8) = psio::from_pssz(&action.rawData).unwrap();
                assert_eq!(tier, SITE_TIER);
                assert!(
                    chunks.len() >= 1 && chunks.len() <= MAX_CHUNKS_PER_ACTION,
                    "1 or 2 chunks in one action"
                );
                chunks.into_iter().map(|chunk| {
                    assert_eq!(
                        ipfs_core::sha256(&chunk.data),
                        chunk.hash,
                        "a chunk has the hash given for it"
                    );
                    assert!(chunk.data.len() <= CHUNK);
                    chunk.hash.into()
                })
            })
            .collect()
    }

    #[test]
    fn the_sites_id_is_the_id_the_files_uploader_gives_the_same_tree() {
        let big = pattern(2 * CHUNK + 77, 0);
        let plan = site(&[
            ("/index.html", b"<p>one</p>"),
            ("/assets/app.js", b"go()"),
            ("/assets/big.wasm", &big),
            ("/_spa", b""),
        ]);
        // The same tree, built by the store's own functions from the same files.
        let file = |data: &[u8]| {
            let list: Vec<(Digest, u32)> = if data.is_empty() {
                vec![(ipfs_core::sha256(data), 0)]
            } else {
                data.chunks(CHUNK)
                    .map(|part| (ipfs_core::sha256(part), part.len() as u32))
                    .collect()
            };
            ipfs_core::file_link(&list)
        };
        let links: Vec<(String, Cid, u64)> = [
            ("index.html", &b"<p>one</p>"[..]),
            ("assets/app.js", b"go()"),
            ("assets/big.wasm", &big),
            ("_spa", b""),
        ]
        .iter()
        .map(|(path, data)| {
            let (cid, tsize) = file(data);
            (path.to_string(), cid, tsize)
        })
        .collect();
        let folders = ipfs_core::build_folders(&links, &[]).unwrap();
        assert_eq!(plan.id, folders.last().unwrap().cid);
        assert_eq!(
            ipfs_core::handle_of(&big),
            links[2].1,
            "a file of three chunks has the handle of its tree"
        );
        assert_eq!((plan.files, plan.bytes), (4, 10 + 4 + big.len() as u64));
        // Three chunks of the big file, three small files (the empty one is the empty chunk); one node; two folders.
        assert_eq!(
            (plan.chunks.len(), plan.nodes.len(), plan.folders.len()),
            (6, 1, 2)
        );
    }

    #[test]
    fn a_first_install_uploads_everything_and_an_identical_second_one_uploads_nothing() {
        let big = pattern(CHUNK + 5, 0);
        let plan = site(&[
            ("/index.html", b"<p>one</p>"),
            ("/assets/app.js", b"go()"),
            ("/bundle.wasm", &big),
        ]);
        let uploader = account!("root");
        let nothing = HashSet::new();

        let chunks = plan.chunk_actions(uploader, &nothing);
        assert_eq!(
            chunk_hashes(&chunks).len(),
            4,
            "two small files and a file of two chunks"
        );
        assert_eq!(chunks.len(), 2, "two chunks in an action");
        assert!(chunks.iter().all(|action| action.sender == uploader));
        let structure = plan.structure_actions(uploader, &nothing);
        assert_eq!(
            structure
                .iter()
                .map(|action| action.method)
                .collect::<Vec<_>>(),
            vec![method("mkNode"), method("putFolder"), method("putFolder")]
        );
        assert_eq!(
            plan.upload_size(&nothing),
            UploadSize {
                chunks: 4,
                chunk_bytes: plan.bytes,
                chunks_sent: 4,
                chunk_bytes_sent: plan.bytes,
                nodes_sent: 1,
                folders_sent: 2
            }
        );

        // The same package again, on the chain that has it: nothing is uploaded. Only the switch is sent.
        let have = after(&plan, &nothing);
        let again = site(&[
            ("/index.html", b"<p>one</p>"),
            ("/assets/app.js", b"go()"),
            ("/bundle.wasm", &big),
        ]);
        assert_eq!(again.id, plan.id);
        assert!(again.chunk_actions(uploader, &have).is_empty());
        assert!(again.structure_actions(uploader, &have).is_empty());
        assert_eq!(
            again.upload_size(&have),
            UploadSize {
                chunks: 4,
                chunk_bytes: plan.bytes,
                ..Default::default()
            }
        );
        // THE SWITCH: the path, the uploader's hold let go, the app's own
        // code entry, and the store's follow last.
        let app = account!("app");
        let switch = again.switch_actions(uploader);
        let sent: Vec<_> = switch
            .iter()
            .map(|action| (action.sender, action.service, action.method))
            .collect();
        assert_eq!(
            sent,
            [
                (app, ipfs::SERVICE, method("setPath")),
                (uploader, ipfs::SERVICE, method("unhold")),
                (app, setcode::SERVICE, method("setEntry")),
                (app, ipfs::SERVICE, method("followEntry")),
            ]
        );
        assert_eq!(
            psio::from_pssz::<(String, String)>(&switch[0].rawData).unwrap(),
            ("/site".to_string(), plan.id.to_string())
        );
        // The entry's hash is the digest of the folder's id: read as a
        // content id it is the id the path was given.
        let (of, kind, hash) =
            psio::from_pssz::<(AccountNumber, u8, [u8; 32])>(&switch[2].rawData).unwrap();
        assert_eq!((of, kind), (app, SITE_KIND));
        assert_eq!(Cid::node(hash).to_string(), plan.id.to_string());
        assert_eq!(
            psio::from_pssz::<(AccountNumber,)>(&switch[3].rawData).unwrap(),
            (app,)
        );
        // The app as its own uploader holds nothing afterwards: no unhold.
        let own: Vec<_> = again
            .switch_actions(app)
            .iter()
            .map(|action| (action.sender, action.method))
            .collect();
        assert_eq!(
            own,
            [
                (app, method("setPath")),
                (app, method("setEntry")),
                (app, method("followEntry"))
            ]
        );
    }

    /// Taking a site down: the entry removed (the hash of zeros), the
    /// folder out of the files, and the store's follow last, all from the
    /// app's account.
    #[test]
    fn a_site_is_taken_down_by_its_entry_its_path_and_the_stores_follow() {
        let app = account!("app");
        let down = remove_site_actions(app);
        let sent: Vec<_> = down
            .iter()
            .map(|action| (action.sender, action.service, action.method))
            .collect();
        assert_eq!(
            sent,
            [
                (app, setcode::SERVICE, method("setEntry")),
                (app, ipfs::SERVICE, method("unpin")),
                (app, ipfs::SERVICE, method("followEntry")),
            ]
        );
        assert_eq!(
            psio::from_pssz::<(AccountNumber, u8, [u8; 32])>(&down[0].rawData).unwrap(),
            (app, SITE_KIND, [0u8; 32])
        );
        assert_eq!(
            psio::from_pssz::<(String,)>(&down[1].rawData).unwrap(),
            ("/site".to_string(),)
        );
        assert_eq!(
            psio::from_pssz::<(AccountNumber,)>(&down[2].rawData).unwrap(),
            (app,)
        );
    }

    #[test]
    fn one_changed_file_uploads_only_its_chunks_and_the_folders_above_it() {
        let big = pattern(3 * CHUNK, 0);
        let other = pattern(CHUNK + 1, 9);
        let before = site(&[
            ("/index.html", b"<p>one</p>"),
            ("/assets/app.js", b"go()"),
            ("/assets/big.wasm", &big),
            ("/media/film.wasm", &other),
        ]);
        let have = after(&before, &HashSet::new());
        let uploader = account!("root");

        // A small file changes: its one chunk, its folder and the site folder. Not `media`, nor either big file.
        let changed = site(&[
            ("/index.html", b"<p>one</p>"),
            ("/assets/app.js", b"went()"),
            ("/assets/big.wasm", &big),
            ("/media/film.wasm", &other),
        ]);
        assert_ne!(changed.id, before.id);
        assert_eq!(
            chunk_hashes(&changed.chunk_actions(uploader, &have)),
            vec![ipfs_core::sha256(b"went()")]
        );
        let structure = changed.structure_actions(uploader, &have);
        assert_eq!(
            structure
                .iter()
                .map(|action| action.method)
                .collect::<Vec<_>>(),
            vec![method("putFolder"), method("putFolder")]
        );
        let size = changed.upload_size(&have);
        assert_eq!(
            (
                size.chunks_sent,
                size.chunk_bytes_sent,
                size.nodes_sent,
                size.folders_sent
            ),
            (1, 6, 0, 2)
        );

        // One megabyte in the middle of a big file changes: that chunk alone, and the file's node.
        let mut edited = big.clone();
        edited[CHUNK + 10] ^= 0xff;
        let changed = site(&[
            ("/index.html", b"<p>one</p>"),
            ("/assets/app.js", b"go()"),
            ("/assets/big.wasm", &edited),
            ("/media/film.wasm", &other),
        ]);
        assert_eq!(
            chunk_hashes(&changed.chunk_actions(uploader, &have)),
            vec![ipfs_core::sha256(&edited[CHUNK..2 * CHUNK])]
        );
        let size = changed.upload_size(&have);
        assert_eq!(
            (
                size.chunks_sent,
                size.chunk_bytes_sent,
                size.nodes_sent,
                size.folders_sent
            ),
            (1, CHUNK as u64, 1, 2)
        );
    }

    /// Text that compresses.
    fn script(lines: usize, seed: u32) -> Vec<u8> {
        (0..lines as u32)
            .flat_map(|i| {
                format!(
                    "export const value{i} = compute({}, \"{seed}\");\n",
                    i.wrapping_mul(2654435761) % 977
                )
                .into_bytes()
            })
            .collect()
    }

    /// What `cargo-psibase` writes into a package for a site in Files:
    /// each file as it is, or compressed and named `<name>.br`.
    fn packaged(files: &[(&str, &[u8])]) -> Vec<(String, Vec<u8>)> {
        use ipfs_core::compress;
        files
            .iter()
            .map(
                |(path, data)| match compress::stored_form(path, data, compress::BEST) {
                    Some(stored) => (format!("{path}{}", ipfs_core::BR_ENDING), stored),
                    None => (path.to_string(), data.to_vec()),
                },
            )
            .collect()
    }

    #[test]
    fn a_site_is_stored_compressed_and_an_identical_second_install_uploads_nothing() {
        use ipfs_core::compress;
        let app = script(40_000, 1);
        let plugin = script(30_000, 2);
        let picture = pattern(5000, 3);
        let files: [(&str, &[u8]); 5] = [
            ("/index.html", b"<p>one</p>"),
            ("/assets/app.js", &app),
            ("/bundle.wasm", &plugin),
            ("/logo.png", &picture),
            ("/_spa", b""),
        ];
        let first = packaged(&files);
        // Which are compressed: what compresses by 5% and is not compressed already (a picture, by its name).
        let names: Vec<&str> = first.iter().map(|(path, _)| path.as_str()).collect();
        assert_eq!(
            names,
            vec![
                "/index.html",
                "/assets/app.js.br",
                "/bundle.wasm.br",
                "/logo.png",
                "/_spa"
            ]
        );
        let plan = SitePlan::new(account!("app"), first.clone()).unwrap();
        assert_eq!((plan.files, plan.compressed), (5, 2));
        let raw: u64 = files.iter().map(|(_, data)| data.len() as u64).sum();
        assert_eq!(
            plan.bytes,
            first.iter().map(|(_, data)| data.len() as u64).sum::<u64>()
        );
        assert!(plan.bytes * 3 < raw, "{} stored of {raw}", plan.bytes);
        println!("a site of {raw} bytes is stored as {} bytes", plan.bytes);
        // What is stored is the compressed bytes, chunked and hashed as any file: the id is theirs.
        let stored_app = compress::compress(&app, compress::BEST);
        assert!(
            plan.chunks
                .iter()
                .any(|(digest, data)| *digest == ipfs_core::sha256(&stored_app)
                    && *data == stored_app)
        );
        assert!(
            !plan
                .chunks
                .iter()
                .any(|(digest, _)| *digest == ipfs_core::sha256(&app)),
            "the file's own bytes are not stored"
        );
        // The folder holds it under the name it is asked for by, marked compressed; it is put by its IPFS name.
        let top = plan.folders.last().unwrap();
        let entry = top
            .entries
            .iter()
            .find(|entry| entry.name == "bundle.wasm")
            .unwrap();
        assert_eq!(
            (entry.encoding, entry.cid),
            (
                ipfs_core::BR,
                ipfs_core::handle_of(&compress::compress(&plugin, compress::BEST))
            )
        );
        assert_eq!(
            top.entries
                .iter()
                .find(|entry| entry.name == "logo.png")
                .unwrap()
                .encoding,
            ipfs_core::PLAIN
        );
        let uploader = account!("root");
        let nothing = HashSet::new();
        let structure = plan.structure_actions(uploader, &nothing);
        let put: (Vec<EntryIn>,) = psio::from_pssz(&structure.last().unwrap().rawData).unwrap();
        let mut put: Vec<&str> = put.0.iter().map(|entry| entry.name.as_str()).collect();
        put.sort();
        assert_eq!(
            put,
            vec!["_spa", "assets", "bundle.wasm.br", "index.html", "logo.png"]
        );

        // THE SAME PACKAGE BUILT AGAIN: compression gives the same bytes for the same file, so every id is the
        // same and a chain that has the site is sent nothing but the switch.
        let again = packaged(&files);
        assert_eq!(again, first, "the same file compresses to the same bytes");
        let again = SitePlan::new(account!("app"), again).unwrap();
        assert_eq!(again.id, plan.id);
        let have = after(&plan, &nothing);
        assert!(again.chunk_actions(uploader, &have).is_empty());
        assert!(again.structure_actions(uploader, &have).is_empty());
        let size = again.upload_size(&have);
        assert_eq!(
            (
                size.chunks_sent,
                size.chunk_bytes_sent,
                size.nodes_sent,
                size.folders_sent
            ),
            (0, 0, 0, 0)
        );

        // One file changes: its compressed chunk and the folders above it, and nothing else.
        let app2 = script(40_000, 7);
        let changed = SitePlan::new(
            account!("app"),
            packaged(&[
                ("/index.html", b"<p>one</p>"),
                ("/assets/app.js", &app2),
                ("/bundle.wasm", &plugin),
                ("/logo.png", &picture),
                ("/_spa", b""),
            ]),
        )
        .unwrap();
        assert_eq!(
            chunk_hashes(&changed.chunk_actions(uploader, &have)),
            vec![ipfs_core::sha256(&compress::compress(
                &app2,
                compress::BEST
            ))]
        );
        assert_eq!(changed.upload_size(&have).folders_sent, 2);
    }

    #[test]
    fn code_files_go_to_the_objective_tier_and_a_replicated_copy_of_one_is_put_again() {
        let code = pattern(CHUNK + 9, 4);
        let files = || {
            vec![
                ("/app.json".to_string(), b"{}".to_vec()),
                ("/service.wasm".to_string(), code.clone()),
                ("/site/index.html".to_string(), b"<p>one</p>".to_vec()),
            ]
        };
        let plan =
            SitePlan::with_tiers(account!("app"), files(), |path| path == "/service.wasm").unwrap();
        assert_eq!(
            plan.id,
            SitePlan::new(account!("app"), files()).unwrap().id,
            "where a file's bytes are kept is no part of its id"
        );
        let tier_of = |actions: &[Action]| -> Vec<(u8, usize)> {
            actions
                .iter()
                .map(|action| psio::from_pssz::<(Vec<ChunkIn>, u8)>(&action.rawData).unwrap())
                .map(|(chunks, tier)| (tier, chunks.len()))
                .collect()
        };
        // The code's two chunks as objective, the two small files as replicated.
        assert_eq!(
            tier_of(&plan.chunk_actions(account!("app"), &HashSet::new())),
            vec![(ipfs_core::OBJECTIVE, 2), (SITE_TIER, 2)]
        );
        assert_eq!(
            plan.file_ids
                .iter()
                .find(|(path, _)| path == "/service.wasm")
                .unwrap()
                .1,
            ipfs_core::handle_of(&code)
        );

        // A chain that has everything, the code's first chunk only as replicated: that chunk is sent again, as objective.
        let first = Cid::raw(ipfs_core::sha256(&code[..CHUNK]));
        let tiers: HashMap<Cid, i32> = plan
            .handles()
            .into_iter()
            .map(|cid| {
                (
                    cid,
                    if cid == first {
                        1
                    } else if cid.is_raw() && !plan.objective.contains(&cid.digest) {
                        1
                    } else {
                        0
                    },
                )
            })
            .collect();
        let have = plan.stored_in_tier(&tiers);
        assert_eq!(
            tier_of(&plan.chunk_actions(account!("app"), &have)),
            vec![(ipfs_core::OBJECTIVE, 1)]
        );
        assert!(plan.structure_actions(account!("app"), &have).is_empty());
        // Objective everywhere: nothing is sent.
        let tiers: HashMap<Cid, i32> = plan.handles().into_iter().map(|cid| (cid, 0)).collect();
        assert!(plan
            .chunk_actions(account!("app"), &plan.stored_in_tier(&tiers))
            .is_empty());
        // Not stored: everything is.
        let tiers: HashMap<Cid, i32> = plan.handles().into_iter().map(|cid| (cid, -1)).collect();
        assert_eq!(plan.stored_in_tier(&tiers).len(), 0);
    }

    #[test]
    fn the_same_bytes_under_two_names_are_one_chunk() {
        let plan = site(&[
            ("/a.js", b"same"),
            ("/b/a.js", b"same"),
            ("/c.js", b"other"),
        ]);
        assert_eq!(
            chunk_hashes(&plan.chunk_actions(account!("root"), &HashSet::new())).len(),
            2
        );
    }

    #[test]
    fn a_site_the_store_could_not_hold_is_refused_before_anything_is_sent() {
        let fault = SitePlan::new(
            account!("app"),
            vec![("/a/../b.js".to_string(), b"x".to_vec())],
        )
        .unwrap_err()
        .to_string();
        assert!(fault.contains("cannot be stored in Files"), "{fault}");
    }
}
