//! The query service of the file store, `ipfs+1` (`packages/user/Ipfs`):
//! what another service calls of it.

/// On every reply from a site folder: the folder's id.
pub const SITE_VERSION_HEADER: &str = "Psibase-Site-Version";
/// The name, given to `serveSite`, of an account's site when it has no
/// query service to say otherwise. It is no path of the account's files:
/// it names the folder the account's code entry of the kind `SITE_KIND`
/// names, which the file store serves only while it holds that folder as
/// the account's published one.
pub const SITE_FOLDER: &str = "site";

#[crate::service(name = "ipfs+1", dispatch = false, psibase_mod = "crate")]
#[allow(non_snake_case, unused_variables)]
pub mod service {
    use crate::{AccountNumber, HttpReply, HttpRequest, PackageHandle};

    /// The stored bytes of the file a content id names. None: the store
    /// does not have that file (nothing under the id, or a folder).
    /// Answered inside a transaction.
    #[action]
    fn fileSize(handle: PackageHandle) -> Option<u64> {
        unimplemented!()
    }

    /// `request` answered as `account`'s website from the folder `folder`
    /// names: `site` is the folder the account's code entry names (served
    /// only while the file store holds it as published: a 404 that says so
    /// where it does not), any other name a path of the account's files.
    /// None: nothing there.
    #[action]
    fn serveSite(
        account: AccountNumber,
        folder: String,
        request: HttpRequest,
    ) -> Option<HttpReply> {
        unimplemented!()
    }

    /// As `serveSite`, files only: `_spa` is not used, so a path that
    /// names no file is never answered with the folder's `index.html`.
    #[action]
    fn serveSiteFiles(
        account: AccountNumber,
        folder: String,
        request: HttpRequest,
    ) -> Option<HttpReply> {
        unimplemented!()
    }

    /// The file at `apps/<app>/<path>` of `account`'s files, for `app`
    /// (the caller: `app`, a sub-account of it, or its registered server)
    /// to answer on its own host: the type its name says, sandboxed, with
    /// its content id as `ETag` and 304 to a matching `If-None-Match`.
    /// None: no file is there.
    #[action]
    fn serveAppFile(
        app: AccountNumber,
        account: AccountNumber,
        path: String,
        request: HttpRequest,
    ) -> Option<HttpReply> {
        unimplemented!()
    }
}
