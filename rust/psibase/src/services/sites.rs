#![allow(non_snake_case)]
use crate::AccountNumber;

#[allow(dead_code)]
type SitesContentKey = (AccountNumber, String);
/// Decompress content
///
/// `DecompressorInterface` is implemented by services that can decompress content
/// with a specific encoding.
///
/// Decompressor services should not inherit from this struct,
/// instead they should define actions with matching signatures.
///
/// The `sites` service uses decompressor services who implement this interface to
/// decompress content when the client's accepted encodings do not include the
/// content's encoding.
#[allow(dead_code)]
struct DecompressorInterface;
impl DecompressorInterface {
    /// Decompresses content compressed with some algorithm
    #[allow(dead_code, unused_variables)]
    fn decompress(content: Vec<u8>) -> Vec<u8> {
        unimplemented!()
    }
}

#[crate::service(name = "sites", dispatch = false, psibase_mod = "crate")]
#[allow(non_snake_case, unused_variables)]
pub mod service {

    use crate::{http::HttpRequest, AccountNumber, Checksum256};
    use async_graphql::SimpleObject;

    #[table(name = "SitesContentTable", index = 0)]
    #[derive(
        Debug,
        Clone,
        SimpleObject, psio::GraphqlObject,
        psio::PsszPack,
        psio::PsszUnpack,
        psio::PsszView,
        psio::ToPsszSchema,
        psio::JsonText,
        psio::Serde,
    )]
    #[graphql(complex)]
    pub struct SitesContentRow {
        pub account: AccountNumber,
        pub path: psio::pssz::RawString,
        pub contentType: String,
        #[graphql(skip)]
        pub contentHash: Checksum256,
        pub contentEncoding: Option<String>,
        pub csp: Option<String>,
    }

    /// In GraphQL the bytes are hex text, as in JSON.
    #[psio::graphql_object(complex)]
    #[async_graphql::ComplexObject]
    impl SitesContentRow {
        #[allow(non_snake_case)]
        async fn contentHash(&self) -> String {
            psio::to_hex(&self.contentHash)
        }
    }

    impl SitesContentRow {
        #[primary_key]
        fn pk(&self) -> (AccountNumber, psio::pssz::RawString) {
            (self.account, self.path.clone())
        }
    }

    #[table(name = "SiteConfigTable", index = 1)]
    #[derive(
        Debug,
        Clone,
        SimpleObject, psio::GraphqlObject,
        psio::PsszPack,
        psio::PsszUnpack,
        psio::PsszView,
        psio::ToPsszSchema,
        psio::JsonText,
        psio::Serde,
    )]
    pub struct SiteConfigRow {
        #[primary_key]
        pub account: AccountNumber,
        pub spa: bool,
        #[psio(default = true)]
        pub cache: bool,
        pub globalCsp: Option<String>,
        pub proxyAccount: Option<AccountNumber>,
    }

    #[table(name = "SitesDataTable", index = 2)]
    #[derive(
        Debug,
        Clone,
        psio::PsszPack,
        psio::PsszUnpack,
        psio::PsszView,
        psio::ToPsszSchema,
        psio::JsonText,
        psio::Serde,
    )]
    pub struct SitesDataRow {
        #[primary_key]
        pub hash: Checksum256,
        pub data: Vec<u8>,
    }

    #[table(name = "SitesDataRefTable", index = 3)]
    #[derive(
        Debug,
        Clone,
        psio::PsszPack,
        psio::PsszUnpack,
        psio::PsszView,
        psio::ToPsszSchema,
        psio::JsonText,
        psio::Serde,
    )]
    pub struct SitesDataRefRow {
        #[primary_key]
        pub hash: Checksum256,
        pub refs: u32,
    }

    /// Serves a request by looking up the content uploaded to the specified subdomain
    #[action]
    fn serveSys(request: HttpRequest, socket: Option<i32>) -> Option<crate::http::HttpReply> {
        unimplemented!()
    }

    /// Stores content accessible at the caller's subdomain
    #[action]
    fn storeSys(
        path: psio::pssz::RawString,
        contentType: String,
        contentEncoding: Option<String>,
        content: Vec<u8>,
    ) {
        unimplemented!()
    }

    /// Stores content accessible at the caller's subdomain
    #[action]
    fn hardlink(
        path: psio::pssz::RawString,
        contentType: String,
        contentEncoding: Option<String>,
        contentHash: Checksum256,
    ) {
        unimplemented!()
    }

    /// Removes content from the caller's subdomain
    /// The size in bytes of the stored content with this hash, or `None`
    /// if no content with this hash is stored.
    #[action]
    fn getSize(contentHash: Checksum256) -> Option<u32> {
        unimplemented!()
    }

    #[action]
    fn remove(path: psio::pssz::RawString) {
        unimplemented!()
    }

    /// Checks whether a request for content on a site at the given path is valid (such a request will not produce a 404).
    ///
    /// Note: For single-page applications, static assets (e.g. 'style.css') can be checked normally. However, all other assets
    /// are routed client-side, so a route like `/page1` is considered a valid route as long as the SPA serves a root document.
    #[action]
    fn isValidPath(site: AccountNumber, path: psio::pssz::RawString) -> bool {
        unimplemented!()
    }

    /// Get file properties for a given site and path
    #[action]
    fn getProps(site: AccountNumber, path: psio::pssz::RawString) -> Option<SitesContentRow> {
        unimplemented!()
    }

    /// Get raw file data from a site, optionally decompressing it.
    ///
    /// Aborts if the file is not found.
    ///
    /// If the file has no encoding, or decompression is not requested, the raw data is returned.
    /// Otherwise, the data is decompressed. This action aborts if no decompressor is available
    /// for the file's encoding.
    #[action]
    fn getData(site: AccountNumber, path: psio::pssz::RawString, decompress: bool) -> Vec<u8> {
        unimplemented!()
    }

    /// Enables/disables single-page application mode.
    /// When enabled, all content requests return the root document.
    #[action]
    fn enableSpa(enable: bool) {
        unimplemented!()
    }

    /// Sets the Content Security Policy for the specified path (or "*" for a global CSP).
    /// If a specific CSP is set, it takes precedence over the global CSP.
    /// If no specific or global CSP is set, a default CSP is used.
    ///
    /// The CSP string may include the keyword `{{root}}`, which is replaced
    /// with the root domain (including port when present),
    /// e.g. `psibase.localhost:8080` or `example.com`. Use this for
    /// subdomain-scoped sources such as `connect-src 'self' {{root}} *.{{root}}`
    /// so the same policy works wherever the app is served, without
    /// hardcoding hosts.
    #[action]
    fn setCsp(path: psio::pssz::RawString, csp: String) {
        unimplemented!()
    }

    /// Deletes the Content Security Policy for the specified path (or "*" for the global CSP).
    #[action]
    fn deleteCsp(path: psio::pssz::RawString) {
        unimplemented!()
    }

    /// Enables/disables caching of responses (Enabled by default)
    /// Cache strategy:
    /// - `If-None-Match` header is checked against the hash of the content
    /// - The hash is stored in the `ETag` header
    /// - If the hash matches, a 304 Not Modified response is returned
    /// - If the hash does not match, the new content is returned with an updated `ETag` header
    #[action]
    fn enableCache(enable: bool) {
        unimplemented!()
    }

    /// When `serveSys` looks up a path on the caller's site, and no file matches (after SPA and
    /// index rules), it tries the same path on `proxy`'s uploaded content, then on that site's
    /// proxy if configured, and so on.
    ///
    /// Files that exist on the caller's site always take precedence.
    ///
    ///  A proxy chain must not contain a cycle or `setProxy` aborts.
    #[action]
    fn setProxy(proxy: AccountNumber) {
        unimplemented!()
    }

    /// Removes the proxy fallback for the caller's site. No-op if none is set.
    #[action]
    fn clearProxy() {
        unimplemented!()
    }
}

#[test]
fn verify_schema() {
    crate::assert_schema_matches_package::<Wrapper>();
}
