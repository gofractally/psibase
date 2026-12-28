//! The caller must be the client plugin of the initiating app.
//! Authorize returns an opaque request id. Open github/?request=<id> in Home
//! for approval. Only GitHub's own view can set up Vault or edit other grants.
pub const SERVICE: &str = "github";

use psibase_client_plugin::command::Progress;

psibase_client_plugin::interface! {
    pub trait Api = "github" {
        fn login(user: String, service: String, chain: String);
        fn status(repo: String) -> String;
        /// Stream an opaque revision of the initiating app's own grants.
        /// The revision is for cache invalidation only. Authorize operations separately.
        fn access_revision() -> String;
        fn authorize(repo: String, write: bool) -> String;
        /// Ask once for the authenticated GitHub login and numeric user ID.
        /// Open /?request=<id> in @github. Only the initiating app may poll.
        fn authorize_identity() -> String;
        fn poll(id: String) -> String;
        fn release(repo: String);
        /// A JSON-encoded Operation, never a URL, arbitrary body or headers.
        fn execute(repo: String, grant: String, job: String, operation: String) -> String;
        fn cancel(repo: String, job: String);
        // Only github/view can call these methods.
        /// GitHub view only. Read a repository without any write operation.
        fn browse(repo: String, operation: String) -> String;
        /// GitHub view only. Look up the current token owner on GitHub.
        fn profile(repo: String) -> String;
        /// GitHub view only. Ask Vault to approve profile lookup on a saved token.
        fn extend_profile(repo: String, ticket: String) -> String;
        /// GitHub view only. Create local Git clones with the user's permission.
        fn git_repo(request: String) -> String;
        /// Owner-only live PQL over the local connection and grant catalog.
        fn live(query: Vec<u8>) -> psibase_client_plugin::live::Live;
        fn settings() -> String;
        fn request(id: String) -> String;
        fn decide(id: String, allow: bool);
        fn connect(repo: String, write: bool, ticket: String) -> String;
        fn disconnect(repo: String);
        fn revoke(repo: String, app: String);
        fn branches(repo: String, page: u32) -> String;
        // Commands for the owner’s terminal view.
        fn cmd_help() -> Progress;
        fn cmd_connections() -> Progress;
        fn cmd_connect(repo: String) -> Progress;
        fn cmd_disconnect(repo: String) -> Progress;
        fn cmd_whoami(repo: Option<String>) -> Progress;
        fn cmd_repos(page: Option<u32>) -> Progress;
        fn cmd_repo(repo: String) -> Progress;
        fn cmd_branches(repo: String, page: Option<u32>) -> Progress;
        fn cmd_blob(repo: String, sha: String) -> Progress;
        fn cmd_read(repo: String, path: String, branch: Option<String>) -> Progress;
    }
}

pub fn provider() -> api::Proxy<psibase_client_plugin::Remote> {
    api::Proxy(psibase_client_plugin::Remote::new(SERVICE).timeout(0))
}
