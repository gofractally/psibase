//! On a simulated chain, over HTTP as a browser asks: the file store's OWN
//! pages, which its package keeps in the file store itself
//! (gofractally/psibase#2524).

use super::*;
use psibase::services::sites;

const HOST: &str = "psibase.io";
const VERSION: &str = "Psibase-Site-Version";

/// (As a browser asks over https: it takes Brotli, which is how the package's pages are stored.)
fn ask(chain: &Chain, account: &str, target: &str, headers: &[(&str, &str)]) -> HttpReply {
    let headers = headers.iter().chain(&[("Accept-Encoding", "gzip, deflate, br")]).map(|(name, value)| HttpHeader::new(name, value)).collect();
    chain.http(&HttpRequest { host: format!("{account}.{HOST}"), method: "GET".into(), target: target.into(), contentType: "".into(), body: Vec::new().into(), headers }).unwrap()
}

fn get(chain: &Chain, account: &str, target: &str) -> HttpReply {
    ask(chain, account, target, &[])
}

/// As a browser loads a page.
fn page(chain: &Chain, account: &str, target: &str) -> HttpReply {
    ask(chain, account, target, &[("Accept", "text/html,application/xhtml+xml,*/*;q=0.8")])
}

fn site_id(chain: &Chain, who: AccountNumber, folder: &str) -> String {
    entry_at(chain, who, folder).unwrap().cid.to_string()
}

/// THE FILE STORE'S OWN PAGES ARE KEPT IN THE FILE STORE, as its package
/// installs them (gofractally/psibase#2524): the folder `site` of `ipfs`'s
/// own files, with its settings as files of the folder (`_spa`, `_csp`).
/// The account has a site as every listed app has, nothing of its pages is
/// in `sites`, and its query service still answers everything it answered.
#[psibase::test_case(packages("Ipfs"))]
fn the_file_stores_own_pages_are_the_site_folder_of_its_own_files(chain: psibase::Chain) -> Result<(), psibase::Error> {
    let (alice, _) = people(&chain);
    // (A test chain is booted without the pages of the packages it is booted with: stored here as a boot with pages stores them.)
    chain.install_site(&Chain::test_registry(), "Ipfs").unwrap();
    chain.finish_block();
    // The folder is there (what the app store asks before it lists an app) ...
    let version = site_id(&chain, IPFS, "/site");
    // ... and `sites` has no page of this account.
    assert!(sites::Wrapper::push(&chain).getProps(IPFS, "/index.html".into()).get()?.is_none(), "sites still has the Files page");

    // The page, at its own address: from the folder, of this version.
    let front = page(&chain, "ipfs", "/");
    assert_eq!((front.status, front.contentType.as_str(), header(&front, VERSION)), (200, "text/html", version.clone()));
    assert!(!front.body.is_empty());
    // Its policy is the folder's own: the dock may frame it, the vault is framed by it, and nothing wider.
    let policy = header(&front, "Content-Security-Policy");
    assert!(policy.contains("frame-ancestors 'self' home.psibase.io;") && policy.contains("frame-src supervisor.psibase.io vault.psibase.io;"), "{policy}");
    assert!(!policy.contains('*') && !policy.contains("{{"), "{policy}");

    // One document for every address under it: an account's files, a
    // folder that is there, and a path that names nothing (with an ending
    // or without) are the page, for a page load.
    Wrapper::push_from(&chain, alice).mkdir("/docs".into()).get()?;
    put(&chain, alice, "/docs/notes.txt", b"notes");
    chain.finish_block();
    for target in ["/@alice", "/@alice/", "/@alice/docs", "/@alice/nothing", "/@alice/nope.cpp", "/@nobody/x", "/some/route"] {
        let reply = page(&chain, "ipfs", target);
        assert_eq!((reply.status, reply.contentType.as_str(), &reply.body[..]), (200, "text/html", &front.body[..]), "{target}");
        assert_eq!(header(&reply, VERSION), version, "{target}");
    }
    // A file is still its bytes, sandboxed, to whoever asks; a listing is still JSON.
    let file = page(&chain, "ipfs", "/@alice/docs/notes.txt");
    assert_eq!((file.status, &file.body[..], header(&file, "Content-Security-Policy").as_str()), (200, &b"notes"[..], "sandbox; default-src 'none'"));
    let listing = get(&chain, "ipfs", "/@alice/docs");
    assert_eq!((listing.status, listing.contentType.as_str()), (200, "application/json"));
    assert_eq!(get(&chain, "ipfs", "/@alice/nothing").status, 404);
    // The page's own files, and what is not one.
    assert_eq!(get(&chain, "ipfs", "/client/client-plugin.wasm").status, 200);
    assert_eq!(get(&chain, "ipfs", "/assets/none.js").status, 404);
    // The settings are not served: their names are the page's to route, like any name that is no file's.
    assert_eq!(&get(&chain, "ipfs", "/_csp").body[..], &front.body[..]);
    // The shared library is still everybody's.
    assert_eq!(get(&chain, "ipfs", "/common/rootdomain").status, 200);
    Ok(())
}
