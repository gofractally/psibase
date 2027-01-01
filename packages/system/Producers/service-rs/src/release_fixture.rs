//! What the tests of both services of the package share (this crate's
//! and the query service's, which reads this file by its path): a release
//! published as anybody publishes one, an account `root` owns, and what
//! an account runs as the chain's own records say it.
#![allow(dead_code)] // (each of the two uses its part)

use producers_core::{AccountRelease, CodeOf, Release};
use psibase::files_format as files;
use psibase::services::{accounts, auth_delegate, ipfs};
use psibase::*;
use psio::pssz::{BoundedList, BoundedString};

const ROOT: AccountNumber = account!("root");
const AUTH_DELEGATE: AccountNumber = account!("auth-delg");

/// A new account that `root` owns, as every account a package installs
/// is: the producers' decisions reach it by the road S18 holds.
pub fn owned_by_root(chain: &Chain, account: AccountNumber) -> Result<(), psibase::Error> {
    chain.new_account(account)?;
    auth_delegate::Wrapper::push_from(chain, account)
        .setOwner(ROOT)
        .get()?;
    accounts::Wrapper::push_from(chain, account)
        .setAuthServ(AUTH_DELEGATE)
        .get()?;
    chain.start_block();
    Ok(())
}

/// The hash of the code `account` runs, if it runs any.
pub fn code_of(chain: &Chain, account: AccountNumber) -> Option<[u8; 32]> {
    chain
        .kv_get::<CodeRow, _>(CodeRow::DB, &code_key(account))
        .unwrap()
        .filter(|row| row.codeHash != [0u8; 32])
        .map(|row| row.codeHash.into())
}

/// The module `account` runs, as it was compiled: read from the chain's
/// own store of code.
pub fn module_of(chain: &Chain, account: AccountNumber) -> Vec<u8> {
    let row = chain
        .kv_get::<CodeRow, _>(CodeRow::DB, &code_key(account))
        .unwrap()
        .unwrap_or_else(|| panic!("{account} runs no code"));
    let stored = chain
        .kv_get::<CodeByHashRow, _>(
            CodeByHashRow::DB,
            &code_by_hash_key(&row.codeHash, row.vmType, row.vmVersion),
        )
        .unwrap()
        .expect("the code an account runs is stored");
    files::compress::decompress_up_to(&stored.code, stored.inflatedSize as usize)
        .expect("stored code inflates to what its row states")
}

/// `module` with one more custom section, of `mark`: other code (another
/// hash) that does the same.
pub fn marked(module: &[u8], mark: &[u8]) -> Vec<u8> {
    let name = b"build";
    let size = 1 + name.len() + mark.len();
    assert!(size < 128, "one byte says the section's length");
    let mut out = module.to_vec();
    out.extend_from_slice(&[0, size as u8, name.len() as u8]);
    out.extend_from_slice(name);
    out.extend_from_slice(mark);
    out
}

/// The hash an account runs `module` under once its folder is deployed:
/// what a release names for the code file.
pub fn deployed(module: &[u8]) -> [u8; 32] {
    psibase::app_deploy::deployed_code_hash(module)
}

/// Stores `bytes` as an uploader does, in `tier`: the file's id, and the
/// bytes of all its blocks.
pub fn stored(chain: &Chain, who: AccountNumber, bytes: &[u8], tier: u8) -> (files::Cid, u64) {
    let parts: Vec<&[u8]> = if bytes.is_empty() {
        vec![bytes]
    } else {
        bytes.chunks(files::CHUNK).collect()
    };
    let list: Vec<([u8; 32], u32)> = parts
        .iter()
        .map(|part| (files::sha256(part), part.len() as u32))
        .collect();
    for group in parts.chunks(files::MAX_CHUNKS_PER_ACTION) {
        let chunks = group
            .iter()
            .map(|part| ipfs::ChunkIn {
                hash: files::sha256(part).into(),
                data: part.to_vec(),
            })
            .collect();
        ipfs::Wrapper::push_from(chain, who)
            .putChunks(chunks, tier)
            .get()
            .unwrap();
    }
    let (root, nodes) = files::build_tree(&list);
    for node in nodes {
        ipfs::Wrapper::push_from(chain, who)
            .mkNode(
                node.digest.into(),
                node.depth,
                node.children.into_iter().map(Into::into).collect(),
            )
            .get()
            .unwrap();
    }
    (root, files::file_link(&list).1)
}

/// A folder a publisher put into its own files: its id, and the id of
/// each folder directly in it, by its name.
pub struct Published {
    pub folder: [u8; 32],
    pub inside: Vec<(String, [u8; 32])>,
}

impl Published {
    /// The folder named for `account`.
    pub fn of(&self, account: AccountNumber) -> [u8; 32] {
        let name = account.to_string();
        let found = self.inside.iter().find(|(folder, _)| *folder == name);
        found.unwrap_or_else(|| panic!("no folder {name}")).1
    }
}

/// `who` PUBLISHES A RELEASE as anybody does: stores the files of `tree`
/// (path, bytes, tier), each folder of them from the bottom up, and puts
/// the top one at `path` of its own files.
pub fn publish(
    chain: &Chain,
    who: AccountNumber,
    path: &str,
    tree: &[(String, Vec<u8>, u8)],
) -> Published {
    let mut list = Vec::new();
    for (name, bytes, tier) in tree {
        let (id, size) = stored(chain, who, bytes, *tier);
        list.push((name.clone(), id, size));
    }
    let folders = files::build_folders(&list, &[]).unwrap();
    for folder in &folders {
        let entries = folder
            .entries
            .iter()
            .map(|entry| ipfs::EntryIn {
                name: entry.link_name().into_owned(),
                id: entry.cid.to_string(),
            })
            .collect();
        let id = ipfs::Wrapper::push_from(chain, who)
            .putFolder(entries)
            .get()
            .unwrap();
        assert_eq!(id, folder.cid.to_string());
    }
    let top = folders.last().unwrap();
    ipfs::Wrapper::push_from(chain, who)
        .setPath(path.into(), top.cid.to_string())
        .get()
        .unwrap();
    chain.start_block();
    Published {
        folder: top.cid.digest,
        inside: top
            .entries
            .iter()
            .filter(|entry| entry.kind == files::FOLDER)
            .map(|entry| (entry.name.clone(), entry.cid.digest))
            .collect(),
    }
}

/// The files of one account's folder in a release's tree: its manifest,
/// its code files where the store's transactions read them, and a page.
pub fn app_folder(
    account: AccountNumber,
    code: &[(&str, &[u8])],
    page: &str,
) -> Vec<(String, Vec<u8>, u8)> {
    let at = |name: &str| format!("{account}/{name}");
    let mut tree = vec![
        (at("psibase.json"), b"{}".to_vec(), files::REPLICATED),
        (
            at("site/index.html"),
            page.as_bytes().to_vec(),
            files::REPLICATED,
        ),
    ];
    for (name, module) in code {
        tree.push((at(name), module.to_vec(), files::OBJECTIVE));
    }
    tree
}

pub fn code_file(sub: u8, name: &str, module: &[u8]) -> CodeOf {
    CodeOf {
        sub,
        name: BoundedString(name.into()),
        hash: deployed(module),
    }
}

/// An account's own code in its folder, named as a project names its
/// files: `server/<project>.wasm` (the project here has its account's
/// name). The release says whose code a file is; the name does not.
pub fn service_file(account: AccountNumber) -> String {
    format!("server/{account}.wasm")
}

/// Its query service's code: `server/<project>-query.wasm`.
pub fn query_file(account: AccountNumber) -> String {
    format!("server/{account}-query.wasm")
}

/// The folder `account`'s code entry names as its pages, if it has one.
pub fn pages_of(chain: &Chain, account: AccountNumber) -> Option<[u8; 32]> {
    chain
        .kv_get::<CodeEntriesRow, _>(DbId::Native, &code_entries_key(account))
        .unwrap()?
        .entries
        .iter()
        .find(|entry| entry.kind == SITE_KIND)
        .map(|entry| entry.hash.into())
}

/// What a release says of one account: its folder in `out`, and its code
/// files as they are in that folder.
pub fn of_account(
    out: &Published,
    account: AccountNumber,
    code: &[(u8, &str, &[u8])],
) -> AccountRelease {
    AccountRelease {
        account,
        folder: out.of(account),
        code: BoundedList(
            code.iter()
                .map(|(sub, name, module)| code_file(*sub, name, module))
                .collect(),
        ),
    }
}

/// A release of `accounts` (put in the order of their numbers here).
pub fn release_of(out: &Published, label: &str, mut accounts: Vec<AccountRelease>) -> Release {
    accounts.sort_by_key(|of| of.account.value);
    Release {
        folder: out.folder,
        label: BoundedString(label.into()),
        node: None,
        accounts: BoundedList(accounts),
    }
}
